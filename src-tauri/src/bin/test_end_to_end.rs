use std::fs;
use std::io::{Write, BufRead, BufReader};
use std::process::{Command, Stdio};
use std::path::Path;
use serde::{Deserialize, Serialize};
use hound::WavReader;

const WINDOW_SIZE: usize = 512;

#[derive(Debug, Serialize, Deserialize)]
pub struct VadOutput {
    pub speech: bool,
    pub prob: f32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WhisperOutput {
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LlmInput {
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LlmOutput {
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TtsInput {
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TtsOutput {
    pub success: bool,
    pub audio_path: Option<String>,
}

/// 读取WAV文件并提取PCM数据
fn read_wav_file(file_path: &Path) -> Result<Vec<i16>, String> {
    let reader = WavReader::open(file_path)
        .map_err(|e| format!("打开WAV文件失败: {}", e))?;
    
    let spec = reader.spec();
    
    let samples: Vec<i16> = reader.into_samples()
        .filter_map(|s| s.ok())
        .collect();
    
    // 如果需要转换采样率或声道数
    if spec.sample_rate != 16000 || spec.channels != 1 {
        return convert_audio_file(file_path);
    }
    
    Ok(samples)
}

/// 使用ffmpeg将音频转换为16000Hz单声道16位
fn convert_audio_file(file_path: &Path) -> Result<Vec<i16>, String> {
    let output_path = file_path.with_extension("converted.wav");
    
    let output = Command::new("ffmpeg")
        .args(&[
            "-i", file_path.to_str().ok_or("音频文件路径无效".to_string())?,
            "-ar", "16000",
            "-ac", "1",
            "-f", "wav",
            "-y",  // 覆盖输出文件
            output_path.to_str().ok_or("输出文件路径无效".to_string())?,
        ])
        .output()
        .map_err(|e| format!("运行ffmpeg失败: {}", e))?;
    
    if !output.status.success() {
        return Err(format!("ffmpeg转换失败: {}", String::from_utf8_lossy(&output.stderr)));
    }
    
    // 读取转换后的文件
    let reader = WavReader::open(&output_path)
        .map_err(|e| format!("打开转换后的WAV文件失败: {}", e))?;
    
    let samples: Vec<i16> = reader.into_samples()
        .filter_map(|s| s.ok())
        .collect();
    
    // 删除临时文件
    let _ = fs::remove_file(&output_path);
    
    Ok(samples)
}

/// 将i16样本转换为f32
fn samples_to_f32(samples: &[i16]) -> Vec<f32> {
    samples.iter()
        .map(|&s| s as f32 / i16::MAX as f32)
        .collect()
}

/// 获取VAD worker路径
fn get_vad_worker_path() -> std::path::PathBuf {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop(); // 移除可执行文件名
    path.pop(); // 移除 debug/release 目录
    path.pop(); // 移除 target 目录
    path.pop(); // 移除 src-tauri 目录
    path.push("tools");
    path.push("vad_worker");
    path.push("target");
    path.push("release");
    path.push("vad_worker.exe");
    path
}

/// 获取Whisper CLI路径
fn get_whisper_cli_path() -> std::path::PathBuf {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop(); // 移除可执行文件名
    path.pop(); // 移除 debug/release 目录
    path.pop(); // 移除 target 目录
    path.pop(); // 移除 src-tauri 目录
    path.push("tools");
    path.push("whisper");
    path.push("whisper-cli.exe");
    path
}

/// 获取Whisper模型路径
fn get_whisper_model_path() -> String {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop(); // 移除可执行文件名
    path.pop(); // 移除 debug/release 目录
    path.pop(); // 移除 target 目录
    path.pop(); // 移除 src-tauri 目录
    path.push("models");
    path.push("ggml-small-q5_1.bin");
    path.to_str().unwrap_or("models/ggml-small-q5_1.bin").to_string()
}

/// 获取Piper路径
fn get_piper_path() -> std::path::PathBuf {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop(); // 移除可执行文件名
    path.pop(); // 移除 debug/release 目录
    path.pop(); // 移除 target 目录
    path.pop(); // 移除 src-tauri 目录
    path.push("tools");
    path.push("piper");
    path.push("piper.exe");
    path
}

/// 获取Piper模型路径
fn get_piper_model_path() -> String {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop(); // 移除可执行文件名
    path.pop(); // 移除 debug/release 目录
    path.pop(); // 移除 target 目录
    path.pop(); // 移除 src-tauri 目录
    path.push("voices");
    path.push("model.onnx");
    path.to_str().unwrap_or("voices/model.onnx").to_string()
}

/// 获取Piper配置路径
fn get_piper_config_path() -> String {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop(); // 移除可执行文件名
    path.pop(); // 移除 debug/release 目录
    path.pop(); // 移除 target 目录
    path.pop(); // 移除 src-tauri 目录
    path.push("voices");
    path.push("model.onnx.json");
    path.to_str().unwrap_or("voices/model.onnx.json").to_string()
}

/// 使用VAD检测语音
fn detect_vad(samples: &[f32]) -> Result<Vec<VadOutput>, String> {
    let vad_worker_path = get_vad_worker_path();
    
    if !vad_worker_path.exists() {
        return Err(format!("VAD Worker不存在: {:?}", vad_worker_path));
    }
    
    let mut process = Command::new(&vad_worker_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("启动VAD Worker失败: {}", e))?;
    
    let mut stdin = process.stdin.take().ok_or("获取VAD Worker stdin失败".to_string())?;
    let stdout = process.stdout.take().ok_or("获取VAD Worker stdout失败".to_string())?;
    let mut reader = BufReader::new(stdout);
    
    let mut outputs = Vec::new();
    
    // 发送音频数据
    for chunk in samples.chunks(WINDOW_SIZE) {
        let mut buffer = Vec::with_capacity(chunk.len() * 4);
        for &sample in chunk {
            let bytes = sample.to_le_bytes();
            buffer.extend_from_slice(&bytes);
        }
        stdin.write_all(&buffer)
            .map_err(|e| format!("写入VAD Worker失败: {}", e))?;
        
        // 读取输出
        let mut line = String::new();
        if reader.read_line(&mut line).is_ok() {
            if let Ok(output) = serde_json::from_str::<VadOutput>(&line.trim()) {
                outputs.push(output);
            }
        }
    }
    
    drop(stdin);
    
    let _ = process.wait();
    
    Ok(outputs)
}

/// 使用Whisper转录音频
fn transcribe_audio(audio_file: &Path) -> Result<String, String> {
    let whisper_cli_path = get_whisper_cli_path();
    let model_path = get_whisper_model_path();
    
    if !whisper_cli_path.exists() {
        return Err(format!("Whisper CLI不存在: {:?}", whisper_cli_path));
    }
    
    let output = Command::new(&whisper_cli_path)
        .args(&[
            "-m", &model_path,
            "-f", audio_file.to_str().ok_or("音频文件路径无效".to_string())?,
            "-l", "zh",
            "--no-timestamps",
        ])
        .output()
        .map_err(|e| format!("运行Whisper CLI失败: {}", e))?;
    
    let stderr = String::from_utf8_lossy(&output.stderr);
    
    // 查找转录结果
    let mut transcript = String::new();
    let mut found_processing = false;
    
    for line in stderr.lines() {
        if line.contains("main: processing") {
            found_processing = true;
            continue;
        }
        
        if found_processing && !line.is_empty()
            && !line.starts_with("whisper_")
            && !line.starts_with("system_info:")
            && !line.starts_with("main:")
            && !line.contains("time =")
            && !line.contains("fallbacks")
            && !line.contains("size") {
            transcript.push_str(line.trim());
        }
    }
    
    if transcript.is_empty() {
        transcript = String::from_utf8_lossy(&output.stdout).trim().to_string();
    }
    
    Ok(transcript)
}

/// 使用Ollama生成回复
fn generate_llm_response(text: &str) -> Result<String, String> {
    let output = Command::new("ollama")
        .args(&["run", "qwen2.5", text])
        .output()
        .map_err(|e| format!("运行Ollama失败: {}", e))?;
    
    if !output.status.success() {
        return Err(format!("Ollama执行失败: {}", String::from_utf8_lossy(&output.stderr)));
    }
    
    let response = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(response)
}

/// 使用Piper生成语音
fn generate_speech(text: &str, output_dir: &Path) -> Result<String, String> {
    let piper_path = get_piper_path();
    let model_path = get_piper_model_path();
    let config_path = get_piper_config_path();
    
    if !piper_path.exists() {
        return Err(format!("Piper不存在: {:?}", piper_path));
    }
    
    // 创建输出目录
    fs::create_dir_all(output_dir)
        .map_err(|e| format!("创建输出目录失败: {}", e))?;
    
    // 生成输出文件名
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let output_file = output_dir.join(format!("response_{}.wav", timestamp));
    
    let mut output = Command::new(&piper_path)
        .args(&[
            "--model", &model_path,
            "--config", &config_path,
            "--output_file", output_file.to_str().ok_or("输出文件路径无效".to_string())?,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("启动Piper失败: {}", e))?;
    
    // 写入文本到Piper的stdin
    if let Some(ref mut stdin) = output.stdin {
        stdin.write_all(text.as_bytes())
            .map_err(|e| format!("写入Piper失败: {}", e))?;
    }
    
    let status = output.wait()
        .map_err(|e| format!("等待Piper完成失败: {}", e))?;
    
    if !status.success() {
        return Err("Piper生成语音失败".to_string());
    }
    
    Ok(output_file.to_str().unwrap_or("").to_string())
}

/// 主测试函数
fn main() {
    println!("=== 端到端测试开始 ===\n");
    
    // 获取测试音频文件路径
    let test_audio_path = Path::new("d:\\programing\\exercise\\web_dev\\desktop-pet\\mvp\\src-tauri\\test\\test.wav");
    let output_dir = Path::new("d:\\programing\\exercise\\web_dev\\desktop-pet\\mvp\\src-tauri\\test_output");
    
    println!("1. 读取测试音频文件: {:?}", test_audio_path);
    let samples = match read_wav_file(test_audio_path) {
        Ok(s) => {
            println!("   成功读取 {} 个样本", s.len());
            s
        }
        Err(e) => {
            eprintln!("   错误: {}", e);
            return;
        }
    };
    
    println!("\n2. 转换样本为f32格式");
    let f32_samples = samples_to_f32(&samples);
    println!("   转换完成");
    
    println!("\n3. 使用VAD检测语音活动");
    let _vad_outputs = match detect_vad(&f32_samples) {
        Ok(outputs) => {
            println!("   VAD检测完成，共 {} 个输出", outputs.len());
            let speech_count = outputs.iter().filter(|o| o.speech).count();
            println!("   检测到语音的窗口数: {}", speech_count);
            outputs
        }
        Err(e) => {
            eprintln!("   错误: {}", e);
            return;
        }
    };
    
    println!("\n4. 使用Whisper转录音频");
    let transcript = match transcribe_audio(test_audio_path) {
        Ok(text) => {
            println!("   转录成功: {}", text);
            text
        }
        Err(e) => {
            eprintln!("   错误: {}", e);
            return;
        }
    };
    
    println!("\n5. 使用Ollama生成回复");
    let llm_response = match generate_llm_response(&transcript) {
        Ok(response) => {
            println!("   LLM回复: {}", response);
            response
        }
        Err(e) => {
            eprintln!("   错误: {}", e);
            return;
        }
    };
    
    println!("\n6. 使用Piper生成语音");
    let audio_path = match generate_speech(&llm_response, output_dir) {
        Ok(path) => {
            println!("   语音生成成功: {}", path);
            path
        }
        Err(e) => {
            eprintln!("   错误: {}", e);
            return;
        }
    };
    
    println!("\n=== 端到端测试完成 ===");
    println!("输入音频: {:?}", test_audio_path);
    println!("转录文本: {}", transcript);
    println!("LLM回复: {}", llm_response);
    println!("输出语音: {:?}", audio_path);
}
