use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use serde::{Deserialize, Serialize};

use crate::app_state::{AudioFrame, VadEvent};

#[derive(Debug, Deserialize, Serialize)]
pub struct VadConfig {
    pub threshold: f32,
    pub min_speech_duration_ms: u32,
    pub min_silence_duration_ms: u32,
    pub window_size_samples: usize,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            threshold: 0.6,
            min_speech_duration_ms: 250,
            min_silence_duration_ms: 300,
            window_size_samples: 512,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VadOutput {
    pub speech: bool,
    pub prob: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VadReady {
    pub ready: bool,
}

pub struct VadWorker {
    process: Option<tokio::process::Child>,
    stdin: Option<tokio::process::ChildStdin>,
    reader: BufReader<tokio::process::ChildStdout>,
    pub config: VadConfig,
    running: bool,
}

impl VadWorker {
    pub async fn new(config: VadConfig) -> Result<Self, String> {
        let mut vad_worker_path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
        vad_worker_path.pop();
        vad_worker_path.pop();
        vad_worker_path.pop();
        vad_worker_path.pop();
        vad_worker_path.push("tools");
        vad_worker_path.push("vad_worker");
        vad_worker_path.push("target");
        vad_worker_path.push("release");
        vad_worker_path.push("vad_worker.exe");

        let vad_worker_path_str = vad_worker_path.to_str().ok_or("无法转换路径为字符串")?;

        log::info!("启动 VAD Worker: {:?}", vad_worker_path_str);

        let mut process = Command::new(vad_worker_path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .map_err(|e| format!("启动 VAD Worker 失败: {}", e))?;

        let stdin = process.stdin.take().ok_or("获取 VAD Worker stdin 失败")?;
        let stdout = process.stdout.take().ok_or("获取 VAD Worker stdout 失败")?;
        let mut reader = BufReader::new(stdout);

        let mut ready_line = String::new();
        match reader.read_line(&mut ready_line).await {
            Ok(0) => return Err("VAD Worker 意外关闭".to_string()),
            Ok(_) => {
                let line = ready_line.trim();
                let ready: VadReady = serde_json::from_str(line)
                    .map_err(|e| format!("解析 VAD 就绪信号失败: {} (原始数据: {})", e, line))?;
                if !ready.ready {
                    return Err("VAD Worker 就绪信号无效".to_string());
                }
                log::info!("[VAD] Worker 已就绪");
            }
            Err(e) => return Err(format!("读取 VAD 就绪信号失败: {}", e)),
        }

        Ok(Self {
            process: Some(process),
            stdin: Some(stdin),
            reader,
            config,
            running: true,
        })
    }

    pub async fn send_audio(&mut self, samples: &[f32]) -> Result<(), String> {
        let stdin = self.stdin.as_mut().ok_or("VAD Worker stdin 已关闭")?;
        
        let mut bytes = Vec::with_capacity(samples.len() * 4);
        for &sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }

        stdin.write_all(&bytes)
            .await
            .map_err(|e| format!("发送音频数据失败: {}", e))?;

        stdin.flush()
            .await
            .map_err(|e| format!("刷新 VAD Worker stdin 失败: {}", e))?;

        Ok(())
    }

    pub async fn receive_result(&mut self) -> Result<Option<VadOutput>, String> {
        let mut line = String::new();

        match self.reader.read_line(&mut line).await {
            Ok(0) => Ok(None),
            Ok(_) => {
                let line = line.trim();
                if line.is_empty() {
                    return Ok(None);
                }
                let output: VadOutput = serde_json::from_str(line)
                    .map_err(|e| format!("解析 VAD 输出失败: {} (原始数据: {})", e, line))?;
                log::debug!("[VAD Worker] 读取结果: speech={}, prob={:.2}", output.speech, output.prob);
                Ok(Some(output))
            }
            Err(e) => Err(format!("读取 VAD 输出失败: {}", e)),
        }
    }

    pub fn kill(&mut self) {
        if let Some(mut process) = self.process.take() {
            let _ = process.kill();
        }
    }

    pub fn stop(&mut self) {
        self.running = false;
        self.stdin = None;
        if let Some(mut process) = self.process.take() {
            let _ = process.kill();
        }
    }
}

impl Drop for VadWorker {
    fn drop(&mut self) {
        if self.running {
            if let Some(mut process) = self.process.take() {
                let _ = process.kill();
            }
        }
    }
}

pub type VadRef = Arc<Mutex<VadWorker>>;

pub struct VadProcessor {
    vad: VadRef,
    running: bool,
}

impl VadProcessor {
    pub fn new(vad: VadRef) -> Self {
        Self {
            vad,
            running: false,
        }
    }

    pub async fn run(
        &mut self,
        mut audio_rx: mpsc::Receiver<AudioFrame>,
        vad_tx: mpsc::Sender<VadEvent>,
        _interrupt_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        self.running = true;
        log::info!("[VAD] 处理器已启动，等待音频输入...");

        while self.running {
            tokio::select! {
                Some(frame) = audio_rx.recv() => {
                    let mut vad = self.vad.lock().await;

                    if let Err(e) = vad.send_audio(&frame.samples).await {
                        log::error!("[VAD] 发送音频失败: {}", e);
                        continue;
                    }

                    match vad.receive_result().await {
                        Ok(Some(output)) => {
                            let mut events = Vec::new();

                            if output.speech {
                                events.push(VadEvent::SpeechStart);
                                log::info!("[VAD] 检测到语音开始 (prob={:.2})", output.prob);

                                events.push(VadEvent::SpeechFrame(AudioFrame {
                                    samples: frame.samples,
                                    sample_rate: frame.sample_rate,
                                    channels: frame.channels,
                                }));
                            } else {
                                events.push(VadEvent::SpeechEnd);
                                log::info!("[VAD] 检测到语音结束");
                            }

                            for event in events {
                                if vad_tx.send(event).await.is_err() {
                                    log::error!("[VAD] 事件发送失败");
                                    break;
                                }
                            }
                        }
                        Ok(None) => {
                            log::debug!("[VAD] 未检测到语音活动");
                        }
                        Err(e) => {
                            log::error!("[VAD] 接收结果失败: {}", e);
                        }
                    }
                }
                else => break,
            }
        }

        log::info!("[VAD] 处理器已停止");
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

pub async fn create_vad(
    _model_path: Option<&str>,
    _config_path: Option<&str>,
) -> Result<VadRef, String> {
    let config = VadConfig::default();
    let vad = VadWorker::new(config).await?;
    Ok(Arc::new(Mutex::new(vad)))
}
