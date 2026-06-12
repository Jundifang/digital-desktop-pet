use tokio::runtime::Runtime;
use tokio::time::{sleep, Duration};
use desktop_pet::{create_vad, create_whisper};
use hound;

fn main() {
    println!("=== VAD + STT 集成测试 ===\n");
    
    let rt = Runtime::new().expect("创建 Tokio 运行时失败");
    
    rt.block_on(async {
        // 获取项目根目录
        let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        project_root.pop(); // 移除可执行文件名
        project_root.pop(); // 移除 debug/release 目录
        project_root.pop(); // 移除 target 目录
        project_root.pop(); // 移除 src-tauri 目录
        
        // 检查 VAD 模型
        let mut vad_model_path = project_root.clone();
        vad_model_path.push("models");
        vad_model_path.push("silero_vad.onnx");
        
        if !vad_model_path.exists() {
            println!("❌ VAD 模型文件不存在: {:?}", vad_model_path);
            return;
        }
        
        // 检查 Whisper 模型
        let mut whisper_model_path = project_root.clone();
        whisper_model_path.push("models");
        whisper_model_path.push("ggml-small-q5_1.bin");
        
        if !whisper_model_path.exists() {
            println!("❌ Whisper 模型文件不存在: {:?}", whisper_model_path);
            return;
        }
        
        println!("1. 启动 VAD Worker...");
        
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
        
        println!("\n3. 测试集成流程 - 使用真实语音文件");
        println!("   读取测试音频文件...");
        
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
        
        println!("   发送 {} 样本到 VAD...", voice_samples.len());
        
        // 发送音频到 VAD
        {
            let mut vad_guard = vad.lock().await;
            if let Err(e) = vad_guard.send_audio(&voice_samples).await {
                println!("   ❌ 发送音频到 VAD 失败: {}", e);
                return;
            }
        }
        
        // 等待 VAD 处理
        sleep(Duration::from_millis(200)).await;
        
        // 接收 VAD 结果
        {
            let mut vad_guard = vad.lock().await;
            match vad_guard.receive_result().await {
                Ok(Some(vad_output)) => {
                    println!("   ✅ VAD 检测结果:");
                    println!("      - 语音活动: {}", vad_output.speech);
                    println!("      - 语音概率: {:.4}", vad_output.prob);
                    
                    if vad_output.speech {
                        println!("\n4. VAD 检测到语音，发送到 STT 进行转录...");

                        // 发送音频到 STT
                        {
                            let mut whisper_guard = whisper.lock().await;
                            if let Err(e) = whisper_guard.process_audio(&voice_samples, vad_output.speech) {
                                println!("   ❌ 发送音频到 STT 失败: {}", e);
                                return;
                            }
                        }

                        println!("   执行转录...");

                        // 执行转录
                        let result = {
                            let mut whisper_guard = whisper.lock().await;
                            whisper_guard.transcribe().await
                        };

                        match result {
                            Ok(text) => {
                                println!("   ✅ 转录完成");
                                println!("      - 转录结果: '{}'", text);
                                if text.is_empty() {
                                    println!("      ℹ️ 注意：转录结果为空（模拟音频可能无法被识别为语音）");
                                }
                            }
                            Err(e) => {
                                println!("   ❌ 转录失败: {}", e);
                            }
                        }
                    } else {
                        println!("\n4. VAD 未检测到语音活动，跳过 STT 转录");
                    }
                }
                Ok(None) => {
                    println!("   ℹ️ VAD 未返回结果");
                }
                Err(e) => {
                    println!("   ❌ 接收 VAD 结果失败: {}", e);
                }
            }
        }
        
        println!("\n5. 测试静音样本...");
        
        // 测试静音样本
        let silent_samples = vec![0.0f32; 16000]; // 1秒静音
        
        {
            let mut vad_guard = vad.lock().await;
            if let Err(e) = vad_guard.send_audio(&silent_samples).await {
                println!("   ❌ 发送静音样本失败: {}", e);
                return;
            }
        }
        
        sleep(Duration::from_millis(200)).await;
        
        {
            let mut vad_guard = vad.lock().await;
            match vad_guard.receive_result().await {
                Ok(Some(vad_output)) => {
                    println!("   ✅ VAD 检测结果:");
                    println!("      - 语音活动: {}", vad_output.speech);
                    println!("      - 语音概率: {:.4}", vad_output.prob);
                    
                    if !vad_output.speech {
                        println!("   ✅ VAD 正确识别静音（无语音活动）");
                    }
                }
                Ok(None) => {
                    println!("   ℹ️ VAD 未返回结果");
                }
                Err(e) => {
                    println!("   ❌ 接收 VAD 结果失败: {}", e);
                }
            }
        }
        
        println!("\n✅ VAD + STT 集成测试完成");
    });
    
    println!("\n=== 测试完成 ===");
}
