use std::process::{Command, Stdio};
use std::sync::Arc;
use std::path::Path;
use tokio::sync::mpsc;
use crate::app_state::{TranscriptEvent, VadEvent};

const CHINESE_PROMPT: &str = "转录为简体中文，仅输出语音内容，含标点";

#[derive(Clone)]
pub struct WhisperConfig {
    pub model_path: String,
    pub language: String,
    pub translate: bool,
    pub n_threads: i32,
    pub sample_rate: u32,
}

impl Default for WhisperConfig {
    fn default() -> Self {
        Self {
            model_path: "models/ggml-small-q5_1.bin".to_string(),
            language: "zh".to_string(),
            translate: false,
            n_threads: 8,
            sample_rate: 16000,
        }
    }
}

pub struct WhisperWorker {
    pub config: WhisperConfig,
    audio_buffer: Vec<f32>,
}

impl WhisperWorker {
    pub fn new(config: WhisperConfig) -> Result<Self, String> {
        log::info!(
            "初始化 Whisper Worker: 模型={}, 语言={}",
            config.model_path, config.language
        );

        Ok(Self {
            config,
            audio_buffer: Vec::with_capacity(16000 * 30),
        })
    }

    pub fn process_audio(&mut self, samples: &[f32], is_speech: bool) -> Result<Option<String>, String> {
        if is_speech {
            self.audio_buffer.extend_from_slice(samples);
        }
        Ok(None)
    }

    pub async fn transcribe(&mut self) -> Result<String, String> {
        if self.audio_buffer.is_empty() {
            return Ok(String::new());
        }

        let temp_dir = std::env::temp_dir();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let temp_path = temp_dir.join(format!("whisper_audio_{}.wav", timestamp));
        let temp_path_str = temp_path.to_str().unwrap().to_string();

        Self::write_wav_file(&temp_path_str, &self.audio_buffer, self.config.sample_rate)
            .map_err(|e| format!("写入 WAV 文件失败: {}", e))?;

        let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        project_root.pop();
        project_root.pop();
        project_root.pop();
        project_root.pop();

        let mut whisper_cli_path = project_root.clone();
        whisper_cli_path.push("tools");
        whisper_cli_path.push("whisper");
        whisper_cli_path.push("whisper-cli.exe");

        if !whisper_cli_path.exists() {
            return Err(format!("Whisper CLI 不存在: {:?}", whisper_cli_path));
        }

        let model_path = if Path::new(&self.config.model_path).is_absolute() {
            self.config.model_path.clone()
        } else {
            let mut path = project_root.clone();
            path.push(&self.config.model_path);
            path.to_string_lossy().to_string()
        };

        if !Path::new(&model_path).exists() {
            return Err(format!("模型文件不存在: {}", model_path));
        }

        log::info!("调用 Whisper CLI 处理音频: {} ({} 样本)", temp_path_str, self.audio_buffer.len());

        let output = Command::new(&whisper_cli_path)
            .arg(&temp_path_str)
            .arg("--model")
            .arg(&model_path)
            .arg("--language")
            .arg(&self.config.language)
            .arg("--threads")
            .arg(self.config.n_threads.to_string())
            .arg("--prompt")
            .arg(CHINESE_PROMPT)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .output()
            .map_err(|e| format!("启动 Whisper CLI 失败: {}", e))?;

        let _ = std::fs::remove_file(&temp_path);

        if !output.status.success() {
            return Err(format!("Whisper CLI 执行失败: {}", String::from_utf8_lossy(&output.stderr)));
        }

        let raw_result = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let parsed_result = Self::parse_whisper_output(&raw_result);
        log::info!("Whisper 转录结果: {}", parsed_result);

        self.audio_buffer.clear();
        Ok(parsed_result)
    }

    pub fn clear_buffer(&mut self) {
        self.audio_buffer.clear();
    }

    pub fn buffer_len(&self) -> usize {
        self.audio_buffer.len()
    }

    pub fn duration_ms(&self) -> u64 {
        (self.audio_buffer.len() as u64 * 1000) / self.config.sample_rate as u64
    }

    fn parse_whisper_output(raw: &str) -> String {
        let re = regex::Regex::new(r"\[\d+:\d+:\d+\.\d+ --> \d+:\d+:\d+\.\d+\]\s*(.*)").unwrap();
        let mut result = String::new();

        for line in raw.lines() {
            if let Some(captures) = re.captures(line) {
                if let Some(text) = captures.get(1) {
                    let text_str = text.as_str();
                    if Self::is_valid_transcript(text_str) {
                        result.push_str(text_str);
                        result.push(' ');
                    }
                }
            }
        }

        result.trim().to_string()
    }

    fn is_valid_transcript(text: &str) -> bool {
        let text = text.trim();

        if text.is_empty() {
            return false;
        }

        if text.starts_with('(') && text.ends_with(')') {
            return false;
        }

        if text.contains("字幕:") {
            return false;
        }

        if text.chars().all(|c| c.is_ascii_punctuation() || c.is_whitespace()) {
            return false;
        }

        true
    }

    fn write_wav_file(path: &str, samples: &[f32], sample_rate: u32) -> Result<(), String> {
        use hound::WavWriter;
        use hound::WavSpec;

        let spec = WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };

        let mut writer = WavWriter::create(path, spec)
            .map_err(|e| format!("创建 WAV 写入器失败: {}", e))?;

        for &sample in samples {
            let int_sample = (sample * 32767.0).clamp(-32768.0, 32767.0) as i16;
            writer.write_sample(int_sample)
                .map_err(|e| format!("写入音频样本失败: {}", e))?;
        }

        writer.finalize()
            .map_err(|e| format!("完成 WAV 文件失败: {}", e))?;

        Ok(())
    }
}

pub type WhisperRef = Arc<tokio::sync::Mutex<WhisperWorker>>;

pub struct SttProcessor {
    whisper: WhisperRef,
    running: bool,
}

impl SttProcessor {
    pub fn new(whisper: WhisperRef) -> Self {
        Self {
            whisper,
            running: false,
        }
    }

    pub async fn run(
        &mut self,
        mut vad_rx: mpsc::Receiver<VadEvent>,
        stt_tx: mpsc::Sender<TranscriptEvent>,
    ) {
        self.running = true;
        log::info!("[SttProcessor] 处理器已启动");

        while self.running {
            tokio::select! {
                Some(event) = vad_rx.recv() => {
                    match event {
                        VadEvent::SpeechStart => {
                            log::debug!("[SttProcessor] 开始接收语音");
                        }
                        VadEvent::SpeechFrame(frame) => {
                            let mut whisper = self.whisper.lock().await;
                            let _ = whisper.process_audio(&frame.samples, true);
                        }
                        VadEvent::SpeechEnd => {
                            let mut whisper = self.whisper.lock().await;

                            match whisper.transcribe().await {
                                Ok(text) if !text.is_empty() => {
                                    log::info!("[SttProcessor] 最终结果: {}", text);
                                    if stt_tx.send(TranscriptEvent::Final(text)).await.is_err() {
                                        log::error!("[SttProcessor] 发送失败");
                                    }
                                }
                                Ok(_) => {
                                    log::debug!("[SttProcessor] 语音结束但无识别结果");
                                }
                                Err(e) => {
                                    log::error!("[SttProcessor] 转录错误: {}", e);
                                }
                            }
                        }
                    }
                }
                else => break,
            }
        }

        log::info!("[SttProcessor] 处理器已停止");
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

pub fn default_whisper_model_path() -> std::path::PathBuf {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop();
    path.pop();
    path.pop();
    path.pop();
    path.push("models");
    path.push("ggml-small-q5_1.bin");
    path
}

pub async fn create_whisper(model_path: Option<&str>, language: Option<&str>) -> Result<WhisperRef, String> {
    let path = model_path
        .map(|s| s.to_string())
        .unwrap_or_else(|| default_whisper_model_path().to_string_lossy().to_string());

    let mut config = WhisperConfig::default();
    config.model_path = path;
    if let Some(lang) = language {
        config.language = lang.to_string();
    }

    let worker = WhisperWorker::new(config)
        .map_err(|e| format!("创建 Whisper Worker 失败: {}", e))?;

    Ok(Arc::new(tokio::sync::Mutex::new(worker)))
}
