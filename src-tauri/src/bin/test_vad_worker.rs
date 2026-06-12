use tokio::runtime::Runtime;
use tokio::time::{sleep, Duration};
use desktop_pet::{create_vad, VadConfig};
use hound;

fn main() {
    println!("=== VAD Worker 测试程序 ===\n");
    
    let rt = Runtime::new().expect("创建 Tokio 运行时失败");
    
    rt.block_on(async {
        println!("尝试启动 VAD Worker 进程...");
        
        match create_vad(None, None).await {
            Ok(vad) => {
                println!("✅ VAD Worker 进程启动成功");
                let vad_guard = vad.lock().await;
                let vad_config = VadConfig {
                    threshold: vad_guard.config.threshold,
                    min_speech_duration_ms: vad_guard.config.min_speech_duration_ms,
                    min_silence_duration_ms: vad_guard.config.min_silence_duration_ms,
                    window_size_samples: vad_guard.config.window_size_samples,
                };
                drop(vad_guard);
                println!("   配置: 阈值={:.2}, 最小语音时长={}ms, 最小静音时长={}ms, 窗口大小={}样本", 
                    vad_config.threshold, 
                    vad_config.min_speech_duration_ms, 
                    vad_config.min_silence_duration_ms, 
                    vad_config.window_size_samples);
                
                println!("\n测试音频处理...");
                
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
                
                // 发送真实音频样本
                println!("\n发送真实音频样本...");
                
                // 分块发送音频数据（每512个样本一块）
                let window_size = 512;
                for (i, chunk) in voice_samples.chunks(window_size).enumerate() {
                    let mut vad_guard = vad.lock().await;
                    if let Err(e) = vad_guard.send_audio(chunk).await {
                        println!("❌ 发送音频块 {} 失败: {}", i, e);
                        return;
                    }
                    drop(vad_guard);
                    
                    // 等待 VAD Worker 处理数据
                    sleep(Duration::from_millis(50)).await;
                    
                    // 接收 VAD 结果
                    let mut vad_guard = vad.lock().await;
                    match vad_guard.receive_result().await {
                        Ok(Some(output)) => {
                            println!("块 {}: 语音检测={}, 概率={:.4}", i, output.speech, output.prob);
                        }
                        Ok(None) => {
                            println!("块 {}: 未接收到结果", i);
                        }
                        Err(e) => {
                            println!("块 {}: 接收结果失败: {}", i, e);
                        }
                    }
                }
                
                println!("\n测试完成，正在关闭 VAD Worker 进程...");
            }
            Err(e) => {
                println!("❌ VAD Worker 进程启动失败");
                println!("   错误: {}", e);
            }
        }
    });
    
    println!("\n=== 测试完成 ===");
}
