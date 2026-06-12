use serde::{Deserialize, Serialize};
use sysinfo::System;
use std::sync::Arc;
use tokio::sync::Mutex;
use tauri::{AppHandle, Emitter};
use std::process::{Command, Stdio};
use std::io::{BufWriter, Write, Read};
use std::path::PathBuf;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::pipeline::coordinator::{create_and_initialize_pipeline, PipelineCoordinator};
use crate::llm::{OllamaStream, OllamaConfig, DEFAULT_SYSTEM_PROMPT, Message};

#[derive(Serialize, Deserialize)]
pub struct SystemInfo {
    pub os: String,
    pub version: String,
    pub memory_total: u64,
}

#[derive(Serialize, Deserialize)]
pub struct PerformanceMetrics {
    pub cpu_usage: f32,
    pub memory_usage: u64,
    pub memory_percent: f32,
}

#[derive(Serialize, Deserialize)]
pub struct VoiceInfo {
    pub name: String,
    pub description: String,
}

#[derive(Serialize, Deserialize)]
pub struct PipelineStatus {
    pub running: bool,
    pub voices: Vec<VoiceInfo>,
    pub app_state: AppStateInfo,
}

#[derive(Serialize, Deserialize)]
pub struct AppStateInfo {
    pub speaking: bool,
    pub listening: bool,
    pub processing: bool,
}

#[derive(Serialize, Deserialize)]
pub struct TtsOptions {
    pub voice: Option<String>,
    pub speed: Option<f32>,
    pub volume: Option<f32>,
    pub pitch: Option<f32>,
}

static PIPELINE: once_cell::sync::Lazy<Arc<Mutex<Option<PipelineCoordinator>>>> = 
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(None)));

#[tauri::command]
pub fn get_system_info() -> SystemInfo {
    let sys = System::new_all();
    
    SystemInfo {
        os: System::name().unwrap_or_else(|| "Unknown".to_string()),
        version: System::os_version().unwrap_or_else(|| "Unknown".to_string()),
        memory_total: sys.total_memory(),
    }
}

#[tauri::command]
pub fn get_performance_metrics() -> PerformanceMetrics {
    let mut sys = System::new_all();
    sys.refresh_cpu_usage();
    std::thread::sleep(std::time::Duration::from_millis(200));
    sys.refresh_cpu_usage();
    
    let cpu_usage = sys.global_cpu_usage();
    let memory_usage = sys.used_memory();
    let memory_percent = (memory_usage as f32 / sys.total_memory() as f32) * 100.0;
    
    PerformanceMetrics {
        cpu_usage,
        memory_usage,
        memory_percent,
    }
}

#[tauri::command]
pub fn toggle_mode(current_mode: String) -> String {
    match current_mode.as_str() {
        "study" => "idle".to_string(),
        "idle" => "study".to_string(),
        _ => "idle".to_string(),
    }
}

#[tauri::command]
pub async fn init_voice_pipeline(app: AppHandle) -> Result<(), String> {
    let pipeline_arc = PIPELINE.clone();
    {
        let pipeline = pipeline_arc.lock().await;
        if pipeline.is_some() {
            return Err("语音管道已初始化".to_string());
        }
    }
    
    let coordinator = create_and_initialize_pipeline(100).await
        .map_err(|e| format!("初始化管道失败: {}", e))?;
    
    let mut pipeline = pipeline_arc.lock().await;
    *pipeline = Some(coordinator);
    
    // 设置 app_handle
    if let Some(ref mut coord) = pipeline.as_mut() {
        coord.set_app_handle(app);
    }
    
    Ok(())
}

#[tauri::command]
pub async fn start_voice_pipeline() -> Result<(), String> {
    let mut pipeline = PIPELINE.lock().await;
    let coordinator = pipeline.as_mut().ok_or("语音管道未初始化".to_string())?;
    let _ = coordinator.start().await;
    Ok(())
}

#[tauri::command]
pub async fn stop_voice_pipeline() -> Result<(), String> {
    let mut pipeline = PIPELINE.lock().await;
    let coordinator = pipeline.as_mut().ok_or("语音管道未初始化".to_string())?;
    coordinator.stop().await;
    Ok(())
}

#[tauri::command]
pub async fn switch_voice(voice_name: String) -> Result<(), String> {
    let mut pipeline = PIPELINE.lock().await;
    
    if let Some(coordinator) = pipeline.as_mut() {
        coordinator.switch_voice(&voice_name)
    } else {
        Err("语音管道未初始化".to_string())
    }
}

#[tauri::command]
pub async fn list_voices() -> Result<Vec<VoiceInfo>, String> {
    let pipeline = PIPELINE.lock().await;
    
    if let Some(coordinator) = pipeline.as_ref() {
        let voices = coordinator.list_voices();
        let voice_infos: Vec<VoiceInfo> = voices.into_iter()
            .map(|v| VoiceInfo {
                name: v.id.name,
                description: v.description,
            })
            .collect();
        Ok(voice_infos)
    } else {
        Err("语音管道未初始化".to_string())
    }
}

#[tauri::command]
pub async fn test_voice_pipeline() -> Result<(), String> {
    let mut pipeline = PIPELINE.lock().await;
    let coordinator = pipeline.as_mut().ok_or("语音管道未初始化".to_string())?;
    coordinator.test_pipeline().await
}

#[tauri::command]
pub async fn get_pipeline_status() -> Result<PipelineStatus, String> {
    let pipeline = PIPELINE.lock().await;
    
    if let Some(coordinator) = pipeline.as_ref() {
        let voices = coordinator.list_voices();
        let voice_infos: Vec<VoiceInfo> = voices.into_iter()
            .map(|v| VoiceInfo {
                name: v.id.name,
                description: v.description,
            })
            .collect();
        
        Ok(PipelineStatus {
            running: true,
            voices: voice_infos,
            app_state: AppStateInfo {
                speaking: false,
                listening: true,
                processing: false,
            },
        })
    } else {
        Err("语音管道未初始化".to_string())
    }
}

/// 音频缓冲区，用于存储前端发送的音频数据
static AUDIO_BUFFER: once_cell::sync::Lazy<Arc<Mutex<Vec<f32>>>> = 
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(Vec::new())));

/// 处理音频块命令
/// 接收前端发送的音频数据，进行VAD检测和STT识别
#[tauri::command]
pub async fn process_audio_chunk(audio_data: Vec<i16>, sample_rate: u32) -> Result<String, String> {
    let float_data: Vec<f32> = audio_data.iter()
        .map(|&s| s as f32 / i16::MAX as f32)
        .collect();

    let mut stt = crate::STT_COORDINATOR.lock().await;

     if let Some(ref mut coordinator) = *stt {
         if coordinator.status() == crate::stt::SttStatus::Recording {
            if let Err(e) = coordinator.process_audio(&float_data, sample_rate).await {
                log::error!("[STT] 发送音频失败: {}", e);
            }
        }
    }

    Ok(String::new())
}

/// 清空音频缓冲区
#[tauri::command]
#[allow(dead_code)]
pub async fn clear_audio_buffer() -> Result<(), String> {
    let mut buffer = AUDIO_BUFFER.lock().await;
    buffer.clear();
    Ok(())
}

/// 聊天消息
#[derive(Serialize, Deserialize, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

/// 聊天配置
#[derive(Serialize, Deserialize)]
pub struct ChatConfig {
    pub model: String,
    pub temperature: f32,
    pub max_tokens: usize,
    pub stream: bool,
}

/// 流式响应数据
#[derive(Serialize, Clone)]
pub struct StreamChunk {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_duration: Option<u64>,
    pub done: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Ollama 实例
static OLLAMA_INSTANCE: once_cell::sync::Lazy<Arc<Mutex<Option<OllamaStream>>>> = 
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(None)));

/// Ollama 服务状态
static OLLAMA_STARTED: once_cell::sync::Lazy<Arc<Mutex<bool>>> = 
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(false)));

/// 检查 Ollama 服务是否运行
async fn check_ollama_running() -> bool {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .ok();
    
    if let Some(client) = client {
        let result = client
            .get("http://localhost:11434/api/tags")
            .send()
            .await;
        
        result.map(|r| r.status().is_success()).unwrap_or(false)
    } else {
        false
    }
}

/// 启动 Ollama 服务
async fn start_ollama_service() -> Result<(), String> {
    let mut started = OLLAMA_STARTED.lock().await;
    if *started {
        return Ok(());
    }
    
    log::info!("正在启动 Ollama 服务...");
    
    // 在 Windows 上启动 ollama serve
    #[cfg(windows)]
    let output = {
        Command::new("ollama")
            .arg("serve")
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .spawn()
    };
    
    #[cfg(not(windows))]
    let output = {
        Command::new("ollama")
            .arg("serve")
            .spawn()
    };
    
    match output {
        Ok(_) => {
            log::info!("Ollama 服务启动命令已执行，等待服务就绪...");
            *started = true;
            
            // 等待服务启动
            for i in 1..=30 {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                if check_ollama_running().await {
                    log::info!("Ollama 服务已就绪");
                    return Ok(());
                }
                log::debug!("等待 Ollama 服务启动... ({}/30)", i);
            }
            
            Err("Ollama 服务启动超时".to_string())
        }
        Err(e) => {
            log::error!("启动 Ollama 服务失败: {}", e);
            Err(format!("启动 Ollama 服务失败: {}。请确保已安装 Ollama 并添加到 PATH", e))
        }
    }
}

/// 确保 Ollama 服务运行
async fn ensure_ollama_running() -> Result<(), String> {
    if check_ollama_running().await {
        return Ok(());
    }
    
    log::info!("Ollama 服务未运行，尝试启动...");
    start_ollama_service().await
}

/// 获取或创建 Ollama 实例
async fn get_ollama() -> OllamaStream {
    let instance = OLLAMA_INSTANCE.lock().await;
    if let Some(ref ollama) = *instance {
        return ollama.clone();
    }
    drop(instance);
    
    let config = OllamaConfig::default();
    let ollama = OllamaStream::new(config);
    let mut instance = OLLAMA_INSTANCE.lock().await;
    *instance = Some(ollama.clone());
    ollama
}

/// 发送聊天消息（流式响应）
#[tauri::command]
pub async fn send_chat_message(
    app: AppHandle,
    messages: Vec<ChatMessage>,
    _config: ChatConfig,
) -> Result<String, String> {
    // 确保 Ollama 服务运行
    if let Err(e) = ensure_ollama_running().await {
        return Err(e);
    }
    
    let ollama = get_ollama().await;
    
    // 将前端消息转换为后端Message格式
    let ollama_messages: Vec<Message> = messages.iter()
        .map(|msg| Message {
            role: msg.role.clone(),
            content: msg.content.clone(),
        })
        .collect();
    
    // 生成唯一ID
    let message_id = format!("{}-{}", chrono::Utc::now().timestamp_millis(), uuid::Uuid::new_v4());
    
    // 创建事件发送器
    let app_handle = app.clone();
    let id_clone = message_id.clone();
    
    // 使用 tokio spawn 进行异步流式处理
    tokio::spawn(async move {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<crate::app_state::LlmEvent>(100);
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        
        let ollama_clone = ollama.clone();
        let messages_clone = ollama_messages.clone();
        let tx_clone = tx.clone();
        let cancel_clone = cancel_flag.clone();
        
        // 启动生成任务 - 使用chat()方法而不是generate()
        let generate_task = tokio::spawn(async move {
            ollama_clone.chat(&messages_clone, Some(DEFAULT_SYSTEM_PROMPT), tx_clone, cancel_clone).await
        });
        
        // 接收并转发事件
        while let Some(event) = rx.recv().await {
            match event {
                crate::app_state::LlmEvent::Token(token) => {
                    let chunk = StreamChunk {
                        id: id_clone.clone(),
                        content: Some(token),
                        reasoning: None,
                        reasoning_duration: None,
                        done: false,
                        error: None,
                    };
                    let _ = app_handle.emit("chat-stream-chunk", &chunk);
                }
                crate::app_state::LlmEvent::Reasoning(reasoning) => {
                    let chunk = StreamChunk {
                        id: id_clone.clone(),
                        content: None,
                        reasoning: Some(reasoning),
                        reasoning_duration: None,
                        done: false,
                        error: None,
                    };
                    let _ = app_handle.emit("chat-stream-chunk", &chunk);
                }
                crate::app_state::LlmEvent::GenerationEnd(reasoning_duration_ms) => {
                    let chunk = StreamChunk {
                        id: id_clone.clone(),
                        content: None,
                        reasoning: None,
                        reasoning_duration: Some(reasoning_duration_ms),
                        done: true,
                        error: None,
                    };
                    let _ = app_handle.emit("chat-stream-chunk", &chunk);
                    break;
                }
                crate::app_state::LlmEvent::Error(e) => {
                    let chunk = StreamChunk {
                        id: id_clone.clone(),
                        content: None,
                        reasoning: None,
                        reasoning_duration: None,
                        done: true,
                        error: Some(e),
                    };
                    let _ = app_handle.emit("chat-stream-chunk", &chunk);
                    break;
                }
            }
        }
        
        // 等待生成任务完成
        let _ = generate_task.await;
    });
    
    Ok(message_id)
}

/// 发送聊天消息（同步响应）
#[tauri::command]
pub async fn send_chat_message_sync(
    messages: Vec<ChatMessage>,
    _config: ChatConfig,
) -> Result<serde_json::Value, String> {
    // 确保 Ollama 服务运行
    if let Err(e) = ensure_ollama_running().await {
        return Err(e);
    }
    
    let ollama = get_ollama().await;
    
    // 将前端消息转换为后端Message格式
    let ollama_messages: Vec<Message> = messages.iter()
        .map(|msg| Message {
            role: msg.role.clone(),
            content: msg.content.clone(),
        })
        .collect();
    
    // 调用同步聊天 - 使用chat_sync()方法而不是generate_sync()
    let response = ollama.chat_sync(&ollama_messages, Some(DEFAULT_SYSTEM_PROMPT)).await
        .map_err(|e| format!("生成失败: {}", e))?;
    
    Ok(serde_json::json!({
        "content": response,
        "reasoning": null
    }))
}

/// 获取项目根目录
fn get_project_root() -> PathBuf {
    let mut path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    path.pop();
    path.pop();
    path.pop();
    path.pop();
    path
}

/// TTS语音合成命令
/// 将文本转换为语音并保存为WAV文件，返回文件URL
#[tauri::command]
pub async fn tts_synthesize(text: String, options: TtsOptions) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("文本内容为空".to_string());
    }

    log::info!("TTS合成请求: {} 字", text.len());

    let model_path = "voices/model.onnx";
    let mut project_root = get_project_root();
    project_root.push(model_path);
    let model_path_str = project_root.to_string_lossy().to_string();

    let mut piper_path = get_project_root();
    piper_path.push("tools");
    piper_path.push("piper");
    piper_path.push("piper.exe");

    if !piper_path.exists() {
        return Err(format!("Piper可执行文件不存在: {:?}", piper_path));
    }

    if !project_root.exists() {
        return Err(format!("语音模型不存在: {}", model_path_str));
    }

    let piper_path_str = piper_path.to_string_lossy().to_string();
    let speed = options.speed.unwrap_or(1.0);

    let mut command = Command::new(&piper_path_str);
    command
        .arg("--model")
        .arg(&model_path_str)
        .arg("--output-raw")
        .arg("--sample-rate")
        .arg("22050")
        .arg("--speed")
        .arg(speed.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());

    log::info!("启动 Piper: {:?}", command);

    let mut child = command.spawn().map_err(|e| format!("启动Piper失败: {}", e))?;

    let stdin = child.stdin.take().ok_or("无法获取stdin")?;
    let stdout = child.stdout.take().ok_or("无法获取stdout")?;

    let mut writer = BufWriter::new(stdin);
    writer.write_all(text.as_bytes()).map_err(|e| format!("写入文本失败: {}", e))?;
    writer.write_all(b"\n").map_err(|e| format!("写入换行失败: {}", e))?;
    writer.flush().map_err(|e| format!("刷新stdin失败: {}", e))?;
    drop(writer);

    let mut reader = stdout;
    let mut audio_buffer: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 4096];

    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                audio_buffer.extend_from_slice(&buffer[..n]);
            }
            Err(e) => {
                return Err(format!("读取音频数据失败: {}", e));
            }
        }
    }

    child.wait().map_err(|e| format!("等待Piper进程失败: {}", e))?;

    if audio_buffer.is_empty() {
        return Err("未生成任何音频数据".to_string());
    }

    log::info!("原始音频数据大小: {} 字节", audio_buffer.len());

    let samples: Vec<i16> = audio_buffer
        .chunks(2)
        .map(|chunk| {
            if chunk.len() == 2 {
                i16::from_le_bytes([chunk[0], chunk[1]])
            } else {
                0
            }
        })
        .collect();

    let temp_dir = std::env::temp_dir();
    let file_name = format!("tts_{}.wav", uuid::Uuid::new_v4());
    let wav_path = temp_dir.join(&file_name);

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 22050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer = hound::WavWriter::create(&wav_path, spec)
        .map_err(|e| format!("创建WAV文件失败: {}", e))?;

    for sample in samples {
        writer.write_sample(sample).map_err(|e| format!("写入样本失败: {}", e))?;
    }

    writer.finalize().map_err(|e| format!("finalize WAV文件失败: {}", e))?;

    let wav_data = std::fs::read(&wav_path).map_err(|e| format!("读取WAV文件失败: {}", e))?;
    let base64_audio = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &wav_data);

    let audio_url = format!("data:audio/wav;base64,{}", base64_audio);
    log::info!("TTS生成完成: {} 字节 (base64)", base64_audio.len());

    let _ = std::fs::remove_file(&wav_path);

    Ok(audio_url)
}

#[tauri::command]
pub async fn start_stt_pipeline(app: AppHandle) -> Result<(), String> {
    let mut stt = crate::STT_COORDINATOR.lock().await;

    if stt.is_some() {
        let status = stt.as_ref().unwrap().status();
        if status == crate::stt::SttStatus::Recording {
            return Err("STT 已经在录音中".to_string());
        }
    }

    let mut coordinator = crate::stt::SttCoordinator::new();
    coordinator.start(app).await?;

    *stt = Some(coordinator);

    Ok(())
}

#[tauri::command]
pub async fn stop_stt_pipeline() -> Result<(), String> {
    let mut stt = crate::STT_COORDINATOR.lock().await;

    if let Some(mut coordinator) = stt.take() {
        coordinator.stop().await?;
    }

    Ok(())
}

#[tauri::command]
pub fn start_selection_hook(app: AppHandle) -> Result<(), String> {
    crate::selection_hook::start_selection_hook(app)
}

#[tauri::command]
pub fn stop_selection_hook() -> Result<(), String> {
    crate::selection_hook::stop_selection_hook()
}

#[tauri::command]
pub fn is_selection_hook_running() -> bool {
    crate::selection_hook::is_hook_running()
}

#[tauri::command]
pub fn clear_toolbar_visible() {
    crate::selection_hook::clear_toolbar_visible()
}
