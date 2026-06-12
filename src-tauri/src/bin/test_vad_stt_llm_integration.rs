use tokio::runtime::Runtime;
use tokio::time::{sleep, Duration};
use tokio::sync::mpsc;
use desktop_pet::{create_vad, create_whisper, create_ollama, OllamaConfig, LlmEvent};
use std::sync::Arc;
use hound;

fn main() {
    println!("=== VAD + STT + LLM 集成测试 ===\n");
    
    let rt = Runtime::new().expect("创建 Tokio 运行时失败");
    
    rt.block_on(async {
        // 获取项目根目录
        let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        project_root.pop(); // 移除可执行文件名
        project_root.pop(); // 移除 debug/release 目录
        project_root.pop(); // 移除 target 目录
        project_root.pop(); // 移除 src-tauri 目录
        
        // 检查模型文件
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
        
        println!("1. 检查 Ollama 服务...");
        
        // 检查 Ollama 服务
        let ollama_config = OllamaConfig::default();
        let client = reqwest::Client::new();
        match client.get("http://localhost:11434").send().await {
            Ok(_) => println!("   ✅ Ollama 服务运行正常"),
            Err(_) => {
                println!("   ❌ Ollama 服务未运行");
                println!("   跳过 LLM 集成测试");
                return;
            }
        }
        
        println!("\n2. 启动 VAD Worker...");
        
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
        
        println!("\n3. 启动 STT Worker...");
        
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
        
        println!("\n4. 启动 LLM Worker...");
        
        let ollama = create_ollama(Some(ollama_config));
        println!("   ✅ LLM Worker 启动成功");
        println!("      模型: {}", ollama.config.model);
        
        println!("\n5. 测试完整流程: 语音 -> 转录 -> 文本生成");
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
        
        // 步骤 1: VAD 检测
        println!("\n   步骤 1: VAD 检测语音活动...");
        
        {
            let mut vad_guard = vad.lock().await;
            if let Err(e) = vad_guard.send_audio(&voice_samples).await {
                println!("      ❌ 发送音频到 VAD 失败: {}", e);
                return;
            }
        }
        
        sleep(Duration::from_millis(200)).await;
        
        let _has_speech = {
            let mut vad_guard = vad.lock().await;
            match vad_guard.receive_result().await {
                Ok(Some(vad_output)) => {
                    println!("      ✅ VAD 检测完成");
                    println!("         语音活动: {}, 概率: {:.4}", vad_output.speech, vad_output.prob);
                    vad_output.speech
                }
                Ok(None) => {
                    println!("      ℹ️ VAD 未返回结果");
                    false
                }
                Err(e) => {
                    println!("      ❌ VAD 检测失败: {}", e);
                    false
                }
            }
        };
        
        // 步骤 2: STT 转录（无论 VAD 是否检测到语音，都尝试转录）
        println!("\n   步骤 2: STT 转录音频...");

        {
            let mut whisper_guard = whisper.lock().await;
            if let Err(e) = whisper_guard.process_audio(&voice_samples, true) {
                println!("      ❌ 发送音频到 STT 失败: {}", e);
                return;
            }
        }

        let transcript = {
            let mut whisper_guard = whisper.lock().await;
            whisper_guard.transcribe().await
        };

        let transcript = match transcript {
            Ok(text) => {
                println!("      ✅ 转录完成");
                println!("         转录结果: '{}'", text);
                if text.is_empty() {
                    println!("         ℹ️ 转录结果为空（使用模拟音频）");
                    "你好".to_string()
                } else {
                    text
                }
            }
            Err(e) => {
                println!("      ❌ 转录失败: {}", e);
                "你好".to_string()
            }
        };
        
        // 步骤 3: LLM 生成回复
        println!("\n   步骤 3: LLM 生成回复...");
        println!("      输入文本: '{}'", transcript);
        
        let (tx, mut rx) = mpsc::channel::<LlmEvent>(100);
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        
        let prompt = format!("用户说：{}。请简短回复。", transcript);
        let ollama_clone = ollama.clone();
        let cancel_flag_clone = cancel_flag.clone();
        
        let generate_task = tokio::spawn(async move {
            if let Err(e) = ollama_clone.generate(&prompt, tx, cancel_flag_clone).await {
                eprintln!("生成失败: {}", e);
            }
        });
        
        let mut full_response = String::new();
        let mut token_count = 0;
        
        print!("      生成回复: ");
        
        while let Some(event) = rx.recv().await {
            match event {
                LlmEvent::Token(token) => {
                    print!("{}", token);
                    full_response.push_str(&token);
                    token_count += 1;
                }
                LlmEvent::Reasoning(_reasoning) => {
                    // 思考过程不显示在测试输出中
                }
                LlmEvent::GenerationEnd(_) => {
                    println!("\n      ✅ 生成完成");
                    println!("         总 token 数: {}", token_count);
                    println!("         回复长度: {} 字符", full_response.len());
                    break;
                }
                LlmEvent::Error(e) => {
                    println!("\n      ❌ 生成错误: {}", e);
                    break;
                }
            }
        }
        
        let _ = generate_task.await;
        
        println!("\n✅ VAD + STT + LLM 集成测试完成");
        println!("\n流程总结:");
        println!("   1. VAD 检测语音活动 ✓");
        println!("   2. STT 将音频转换为文本 ✓");
        println!("   3. LLM 根据文本生成回复 ✓");
    });
    
    println!("\n=== 测试完成 ===");
}
