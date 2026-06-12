use tokio::runtime::Runtime;
use desktop_pet::create_whisper;
use hound;

fn main() {
    println!("=== STT Worker 测试程序 ===\n");

    let rt = Runtime::new().expect("创建 Tokio 运行时失败");

    rt.block_on(async {
        println!("尝试启动 STT Worker...");

        let mut model_path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        model_path.pop();
        model_path.pop();
        model_path.pop();
        model_path.pop();
        model_path.push("models");
        model_path.push("ggml-small-q5_1.bin");

        let model_path_str = model_path.to_str().unwrap_or("models/ggml-small-q5_1.bin");

        if !model_path.exists() {
            println!("❌ Whisper 模型文件不存在: {}", model_path_str);
            println!("   请确保模型文件已下载到 models/ 目录");
            return;
        }

        match create_whisper(Some(model_path_str), Some("zh")).await {
            Ok(whisper_ref) => {
                println!("✅ STT Worker 启动成功");

                let test_audio_path = std::path::Path::new("d:\\programing\\exercise\\web_dev\\desktop-pet\\mvp\\src-tauri\\test\\test.wav");
                let voice_samples: Vec<f32> = match hound::WavReader::open(test_audio_path) {
                    Ok(reader) => {
                        let spec = reader.spec();
                        println!("   音频信息: {}Hz, {}声道, {}位", spec.sample_rate, spec.channels, spec.bits_per_sample);

                        let samples: Vec<i16> = reader.into_samples().filter_map(|s| s.ok()).collect();
                        println!("   成功读取 {} 个样本", samples.len());

                        let samples_f32: Vec<f32> = samples.iter().map(|&s| s as f32 / i16::MAX as f32).collect();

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

                println!("发送真实音频样本...");
                {
                    let mut whisper = whisper_ref.lock().await;
                    if let Err(e) = whisper.process_audio(&voice_samples, true) {
                        println!("❌ 处理音频样本失败: {}", e);
                        return;
                    }
                }

                println!("执行转录...");
                let result = {
                    let mut whisper = whisper_ref.lock().await;
                    whisper.transcribe().await
                };

                match result {
                    Ok(text) => {
                        println!("✅ 转录成功");
                        println!("   结果: '{}'", text);
                    }
                    Err(e) => {
                        println!("❌ 转录失败: {}", e);
                    }
                }

                println!("\n测试完成，正在关闭 STT Worker...");
            }
            Err(e) => {
                println!("❌ STT Worker 启动失败");
                println!("   错误: {}", e);
            }
        }
    });

    println!("\n=== 测试完成 ===");
}
