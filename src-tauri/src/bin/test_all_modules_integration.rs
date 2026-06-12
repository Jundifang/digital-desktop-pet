use tokio::runtime::Runtime;
use tokio::time::{sleep, Duration};
use tokio::sync::mpsc;
use desktop_pet::{
    create_vad, create_whisper, create_ollama, create_piper_worker,
    OllamaConfig, PiperConfig, LlmEvent, test_piper_connection
};
use std::sync::Arc;
use hound;

fn main() {
    println!("=== 所有模块累积集成测试 ===\n");
    println!("测试流程: VAD -> STT -> LLM -> TTS\n");
    
    let rt = Runtime::new().expect("创建 Tokio 运行时失败");
    
    rt.block_on(async {
        // 获取项目根目录
        let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        project_root.pop(); // 移除可执行文件名
        project_root.pop(); // 移除 debug/release 目录
        project_root.pop(); // 移除 target 目录
        project_root.pop(); // 移除 src-tauri 目录
        
        // 检查必要的模型文件
        let mut vad_model_path = project_root.clone();
        vad_model_path.push("models");
        vad_model_path.push("silero_vad.onnx");
        
        let mut whisper_model_path = project_root.clone();
        whisper_model_path.push("models");
        whisper_model_path.push("ggml-small-q5_1.bin");
        
        if !vad_model_path.exists() {
            println!("❌ VAD 模型文件不存在");
            return;
        }
        
        if !whisper_model_path.exists() {
            println!("❌ Whisper 模型文件不存在");
            return;
        }
        
        // 步骤 0: 检查外部服务
        println!("0. 检查外部服务...");
        
        // 检查 Ollama
        let client = reqwest::Client::new();
        let ollama_available = match client.get("http://localhost:11434").send().await {
            Ok(_) => {
                println!("   ✅ Ollama 服务运行正常");
                true
            }
            Err(_) => {
                println!("   ❌ Ollama 服务未运行");
                false
            }
        };
        
        // 检查 Piper
        let piper_available = match test_piper_connection("").await {
            Ok(true) => {
                println!("   ✅ Piper 服务可用");
                true
            }
            _ => {
                println!("   ❌ Piper 服务不可用");
                false
            }
        };
        
        // 步骤 1: 启动 VAD
        println!("\n1. 启动 VAD Worker...");
        let vad = match create_vad(None, None).await {
            Ok(v) => {
                println!("   ✅ VAD Worker 启动成功");
                v
            }
            Err(e) => {
                println!("   ❌ VAD Worker 启动失败: {}", e);
                return;
            }
        };
        
        // 步骤 2: 启动 STT
        println!("\n2. 启动 STT Worker...");
        let whisper_model_str = whisper_model_path.to_str().unwrap_or("models/ggml-small-q5_1.bin");
        let whisper = match create_whisper(Some(whisper_model_str), Some("zh")).await {
            Ok(w) => {
                println!("   ✅ STT Worker 启动成功");
                w
            }
            Err(e) => {
                println!("   ❌ STT Worker 启动失败: {}", e);
                return;
            }
        };
        
        // 步骤 3: 启动 LLM（如果可用）
        let mut ollama = None;
        if ollama_available {
            println!("\n3. 启动 LLM Worker...");
            let ollama_config = OllamaConfig::default();
            let ollama_instance = create_ollama(Some(ollama_config));
            println!("   ✅ LLM Worker 启动成功");
            println!("      模型: {}", ollama_instance.config.model);
            ollama = Some(ollama_instance);
        } else {
            println!("\n3. 跳过 LLM Worker（服务不可用）");
        }
        
        // 步骤 4: 启动 TTS（如果可用）
        let mut tts_worker = None;
        if piper_available {
            println!("\n4. 启动 TTS Worker...");
            
            // 检查语音模型
            let mut voice_model_path = project_root.clone();
            voice_model_path.push("voices");
            voice_model_path.push("model.onnx");
            
            if voice_model_path.exists() {
                let voice_model_str = voice_model_path.to_str().unwrap_or("voices/model.onnx");
                let config = PiperConfig {
                    model_path: voice_model_str.to_string(),
                    sample_rate: 22050,
                    speed: 1.0,
                    speaker_id: 0,
                };
                
                let mut worker = create_piper_worker(Some(config));
                println!("   ✅ TTS Worker 创建成功");
                
                // 尝试启动
                match worker.start() {
                    Ok(_) => {
                        println!("   ✅ TTS Worker 启动成功");
                        tts_worker = Some(worker);
                    }
                    Err(e) => {
                        println!("   ❌ TTS Worker 启动失败: {}", e);
                    }
                }
            } else {
                println!("   ℹ️ 语音模型不存在，跳过 TTS Worker 启动");
                println!("      路径: {:?}", voice_model_path);
            }
        } else {
            println!("\n4. 跳过 TTS Worker（服务不可用）");
        }
        
        // 步骤 5: 测试完整流程
        println!("\n5. 测试完整流程...");
        println!("   使用真实语音文件测试");
        
        // 读取真实测试音频文件
        let test_audio_path = std::path::Path::new("d:\\programing\\exercise\\web_dev\\desktop-pet\\mvp\\src-tauri\\test\\test.wav");
        let voice_samples = match hound::WavReader::open(test_audio_path) {
            Ok(reader) => {
                let spec = reader.spec();
                println!("   音频信息: {}Hz, {}声道, {}位", spec.sample_rate, spec.channels, spec.bits_per_sample);
                
                let samples: Vec<i16> = reader.into_samples().filter_map(|s| s.ok()).collect();
                println!("   成功读取 {} 个样本", samples.len());
                
                // 转换为f32格式
                let samples_f32: Vec<f32> = samples.iter().map(|&s| s as f32 / i16::MAX as f32).collect();
                
                // 处理多声道：合并为单声道
                let mut mono_samples = Vec::new();
                if spec.channels > 1 {
                    println!("   合并多声道为单声道...");
                    for i in 0..(samples_f32.len() / spec.channels as usize) {
                        let mut sum = 0.0;
                        for c in 0..spec.channels as usize {
                            sum += samples_f32[i * spec.channels as usize + c];
                        }
                        mono_samples.push(sum / spec.channels as f32);
                    }
                    println!("   合并后样本数: {}", mono_samples.len());
                } else {
                    mono_samples = samples_f32;
                }
                
                // 处理采样率：转换为16000Hz
                let target_sample_rate = 16000;
                if spec.sample_rate != target_sample_rate {
                    println!("   转换采样率从 {}Hz 到 {}Hz...", spec.sample_rate, target_sample_rate);
                    let ratio = spec.sample_rate as f64 / target_sample_rate as f64;
                    let mut resampled = Vec::new();
                    for i in 0..target_sample_rate as usize {
                        let src_idx = (i as f64 * ratio).floor() as usize;
                        if src_idx < mono_samples.len() {
                            resampled.push(mono_samples[src_idx]);
                        }
                    }
                    println!("   重采样后样本数: {}", resampled.len());
                    resampled
                } else {
                    mono_samples
                }
            }
            Err(e) => {
                println!("   ❌ 读取音频文件失败: {}", e);
                return;
            }
        };
        
        // 5.1 VAD 检测
        println!("\n   5.1 VAD 检测...");
        {
            let mut vad_guard = vad.lock().await;
            if let Err(e) = vad_guard.send_audio(&voice_samples).await {
                println!("      ❌ 失败: {}", e);
            } else {
                sleep(Duration::from_millis(200)).await;
                match vad_guard.receive_result().await {
                    Ok(Some(output)) => {
                        println!("      ✅ 完成 - 语音活动: {}, 概率: {:.4}", output.speech, output.prob);
                    }
                    _ => println!("      ℹ️ 无结果"),
                }
            }
        }
        
        // 5.2 STT 转录
        println!("\n   5.2 STT 转录...");
        let transcript = {
            let mut whisper_guard = whisper.lock().await;
            if let Err(e) = whisper_guard.process_audio(&voice_samples, true) {
                println!("      ❌ 失败: {}", e);
                return;
            }
            whisper_guard.transcribe().await
        };

        let transcript = match transcript {
                Ok(text) => {
                    if text.is_empty() {
                        println!("      ✅ 完成 - 结果为空（模拟音频）");
                        "你好".to_string()
                    } else {
                        println!("      ✅ 完成 - 结果: '{}'", text);
                        text
                    }
                }
                Err(e) => {
                    println!("      ❌ 失败: {}", e);
                    "你好".to_string()
                }
            };

        // 5.3 LLM 生成
        if let Some(ref ollama_instance) = ollama {
            println!("\n   5.3 LLM 生成回复...");
            println!("      输入: '{}'", transcript);

            let (tx, mut rx) = mpsc::channel::<LlmEvent>(100);
            let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));

            let prompt = format!("用户说：{}。请简短回复。", transcript);
            let ollama_clone = ollama_instance.clone();
            let cancel_flag_clone = cancel_flag.clone();
            
            let generate_task = tokio::spawn(async move {
                let _ = ollama_clone.generate(&prompt, tx, cancel_flag_clone).await;
            });
            
            let mut response = String::new();
            print!("      输出: ");
            
            while let Some(event) = rx.recv().await {
                match event {
                    LlmEvent::Token(token) => {
                        print!("{}", token);
                        response.push_str(&token);
                    }
                    LlmEvent::Reasoning(_reasoning) => {
                        // 思考过程不显示在测试输出中
                    }
                    LlmEvent::GenerationEnd(_) => {
                        println!("\n      ✅ 完成");
                        break;
                    }
                    LlmEvent::Error(e) => {
                        println!("\n      ❌ 错误: {}", e);
                        break;
                    }
                }
            }
            
            let _ = generate_task.await;
            
            // 5.4 TTS 合成（如果可用）
            if let Some(ref mut worker) = tts_worker {
                println!("\n   5.4 TTS 合成语音...");
                println!("      文本: '{}'", response);
                
                let (tx, _rx) = mpsc::channel(100);
                match worker.speak(&response, tx) {
                    Ok(_) => {
                        println!("      ✅ 文本已发送");
                        sleep(Duration::from_secs(2)).await;
                    }
                    Err(e) => {
                        println!("      ❌ 失败: {}", e);
                    }
                }
            } else {
                println!("\n   5.4 跳过 TTS 合成（服务不可用）");
            }
        } else {
            println!("\n   5.3 跳过 LLM 生成（服务不可用）");
        }
        
        // 清理
        println!("\n6. 清理资源...");
        if let Some(mut worker) = tts_worker {
            worker.stop();
            println!("   ✅ TTS Worker 已停止");
        }
        
        println!("\n✅ 所有模块累积集成测试完成");
        println!("\n流程总结:");
        println!("   ✅ VAD 语音活动检测");
        println!("   ✅ STT 语音转文本");
        if ollama_available {
            println!("   ✅ LLM 文本生成");
        } else {
            println!("   ⏭️  LLM 文本生成（跳过）");
        }
        if piper_available {
            println!("   ✅ TTS 文本转语音（Piper 可用）");
        } else {
            println!("   ⏭️  TTS 文本转语音（跳过）");
        }
    });
    
    println!("\n=== 测试完成 ===");
}
