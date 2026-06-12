use std::io::{BufWriter, Write, Read};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::app_state::TtsEvent;

pub struct PiperConfig {
    pub model_path: String,
    pub sample_rate: u32,
    pub speed: f32,
    pub speaker_id: i32,
}

impl Default for PiperConfig {
    fn default() -> Self {
        Self {
            model_path: "voices/model.onnx".to_string(),
            sample_rate: 22050,
            speed: 1.0,
            speaker_id: 0,
        }
    }
}

pub struct PiperWorker {
    process: Option<Child>,
    stdin: Option<BufWriter<std::process::ChildStdin>>,
    stdout: Option<std::process::ChildStdout>,
    config: PiperConfig,
    running: bool,
}

impl PiperWorker {
    pub fn new(config: PiperConfig) -> Self {
        Self {
            process: None,
            stdin: None,
            stdout: None,
            config,
            running: false,
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.running {
            return Err("Piper worker 已经在运行".to_string());
        }

        let model_path = self.config.model_path.clone();
        
        // 获取项目根目录
        let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        project_root.pop(); // 移除可执行文件名
        project_root.pop(); // 移除 debug/release 目录
        project_root.pop(); // 移除 target 目录
        project_root.pop(); // 移除 src-tauri 目录
        
        // 构建 Piper 可执行文件路径
        let mut piper_path = project_root.clone();
        piper_path.push("tools");
        piper_path.push("piper");
        piper_path.push("piper.exe");
        
        let piper_path_str = piper_path.to_str().ok_or("无法转换 Piper 路径为字符串".to_string())?;
        
        let mut command = Command::new(piper_path_str);
        command
            .arg("--model")
            .arg(model_path)
            .arg("--output-raw")
            .arg("--sample-rate")
            .arg(self.config.sample_rate.to_string())
            .arg("--speed")
            .arg(self.config.speed.to_string())
            .arg("--speaker")
            .arg(self.config.speaker_id.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());

        log::info!("启动 Piper worker: {:?}", command);

        let mut child = command.spawn().map_err(|e| format!("启动 Piper 失败: {}", e))?;
        
        let stdin = BufWriter::new(child.stdin.take().ok_or_else(|| "无法获取 stdin".to_string())?);
        let stdout = child.stdout.take().ok_or_else(|| "无法获取 stdout".to_string())?;
        
        self.process = Some(child);
        self.stdin = Some(stdin);
        self.stdout = Some(stdout);
        self.running = true;
        
        log::info!("Piper worker 已启动");
        Ok(())
    }

    pub fn stop(&mut self) {
        if self.running {
            if let Some(mut process) = self.process.take() {
                let _ = process.kill();
                let _ = process.wait();
            }
            self.stdin.take();
            self.stdout.take();
            self.running = false;
            log::info!("Piper worker 已停止");
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn speak(&mut self, text: &str, tx: mpsc::Sender<TtsEvent>) -> Result<(), String> {
        if !self.running {
            return Err("Piper worker 未运行".to_string());
        }

        let stdin = self.stdin.as_mut().ok_or_else(|| "无法获取 stdin".to_string())?;

        stdin.write_all(text.as_bytes())
            .map_err(|e| format!("写入文本失败: {}", e))?;
        stdin.write_all(b"\n")
            .map_err(|e| format!("写入换行失败: {}", e))?;
        stdin.flush()
            .map_err(|e| format!("刷新 stdin 失败: {}", e))?;

        let stdout = self.stdout.as_mut().ok_or_else(|| "无法获取 stdout".to_string())?;

        let mut buffer = [0u8; 4096];
        let mut total_bytes = 0;
        
        loop {
            match stdout.read(&mut buffer) {
                Ok(0) => {
                    break;
                }
                Ok(n) => {
                    let chunk = buffer[..n].to_vec();
                    if let Err(e) = tx.blocking_send(TtsEvent::AudioChunk(chunk)) {
                        log::error!("发送音频块失败: {}", e);
                        return Err(format!("发送音频块失败: {}", e));
                    }
                    total_bytes += n;
                }
                Err(e) => {
                    log::error!("读取 stdout 失败: {}", e);
                    return Err(format!("读取 stdout 失败: {}", e));
                }
            }
        }

        log::debug!("TTS 读取完成，总字节数: {}", total_bytes);

        if let Err(e) = tx.blocking_send(TtsEvent::End) {
            log::error!("发送结束事件失败: {}", e);
            return Err(format!("发送结束事件失败: {}", e));
        }

        Ok(())
    }

    pub fn restart(&mut self) -> Result<(), String> {
        self.stop();
        self.start()
    }

    pub fn set_model(&mut self, model_path: String) {
        self.config.model_path = model_path;
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.config.speed = speed.clamp(0.5, 2.0);
    }

    pub fn set_speaker_id(&mut self, speaker_id: i32) {
        self.config.speaker_id = speaker_id;
    }

    pub fn get_config(&self) -> &PiperConfig {
        &self.config
    }
}

impl Drop for PiperWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

pub type PiperWorkerRef = Arc<std::sync::Mutex<PiperWorker>>;

pub struct TtsProcessor {
    worker: PiperWorkerRef,
    running: bool,
}

impl TtsProcessor {
    pub fn new(worker: PiperWorkerRef) -> Self {
        Self {
            worker,
            running: false,
        }
    }

    pub async fn run(
        &mut self,
        mut sentence_rx: mpsc::Receiver<crate::app_state::SpeakableSentence>,
        tts_tx: mpsc::Sender<TtsEvent>,
        app_state: crate::app_state::AppStateRef,
    ) {
        self.running = true;
        log::info!("TTS 处理器已启动");

        while self.running {
            tokio::select! {
                Some(sentence) = sentence_rx.recv() => {
                    log::info!("TTS 处理句子: {}", sentence.text);
                    
                    let (should_start_worker, start_error) = {
                        let mut worker = self.worker.lock().unwrap();
                        if !worker.is_running() {
                            match worker.start() {
                                Ok(_) => (true, None),
                                Err(e) => (false, Some(e)),
                            }
                        } else {
                            (true, None)
                        }
                    };
                    
                    if let Some(e) = start_error {
                        log::error!("启动 Piper worker 失败: {}", e);
                        let _ = tts_tx.send(TtsEvent::Error(e)).await;
                        continue;
                    }
                    
                    if should_start_worker {
                        app_state.set_speaking(true);
                        
                        let result = {
                            let mut worker = self.worker.lock().unwrap();
                            worker.speak(&sentence.text, tts_tx.clone())
                        };
                        
                        match result {
                            Ok(_) => {
                                log::debug!("语音合成完成");
                            }
                            Err(e) => {
                                log::error!("TTS 合成失败: {}", e);
                                let _ = tts_tx.send(TtsEvent::Error(e)).await;
                            }
                        }
                        
                        app_state.set_speaking(false);
                    }
                }
                else => break,
            }
        }

        log::info!("TTS 处理器已停止");
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

pub fn create_piper_worker(config: Option<PiperConfig>) -> PiperWorker {
    let cfg = config.unwrap_or_default();
    PiperWorker::new(cfg)
}

pub async fn test_piper_connection(_model_path: &str) -> Result<bool, String> {
    // 获取项目根目录
    let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    project_root.pop(); // 移除可执行文件名
    project_root.pop(); // 移除 debug/release 目录
    project_root.pop(); // 移除 target 目录
    project_root.pop(); // 移除 src-tauri 目录
    
    // 构建 Piper 可执行文件路径
    let mut piper_path = project_root.clone();
    piper_path.push("tools");
    piper_path.push("piper");
    piper_path.push("piper.exe");
    
    let piper_path_str = piper_path.to_str().ok_or("无法转换 Piper 路径为字符串".to_string())?;
    
    // 检查 Piper 可执行文件是否存在
    if !piper_path.exists() {
        return Ok(false);
    }
    
    // 使用 --help 测试 Piper 是否可用
    let mut command = Command::new(piper_path_str);
    command
        .arg("--help")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = command.spawn()
        .map_err(|e| format!("启动 Piper 失败: {}", e))?;

    let exit_status = child
        .wait()
        .map_err(|e| format!("等待 Piper 退出失败: {}", e))?;

    Ok(exit_status.success())
}

pub fn list_available_voices() -> Vec<String> {
    // 获取项目根目录
    let mut voices_dir = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    voices_dir.pop(); // 移除可执行文件名
    voices_dir.pop(); // 移除 debug/release 目录
    voices_dir.pop(); // 移除 target 目录
    voices_dir.pop(); // 移除 src-tauri 目录
    voices_dir.push("voices");
    
    if !voices_dir.exists() || !voices_dir.is_dir() {
        return Vec::new();
    }

    voices_dir
        .read_dir()
        .unwrap_or_else(|_| std::fs::read_dir(".").unwrap())
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if path.extension().map_or(false, |ext| ext == "onnx") {
                Some(path.file_stem()?.to_string_lossy().to_string())
            } else {
                None
            }
        })
        .collect()
}

pub fn find_voice_model(voice_name: &str) -> Option<String> {
    let voice_dir = std::path::Path::new("voices").join(voice_name);
    if !voice_dir.exists() || !voice_dir.is_dir() {
        return None;
    }

    let model_file = voice_dir.join("model.onnx");
    if model_file.exists() {
        Some(model_file.to_string_lossy().to_string())
    } else {
        None
    }
}
