use std::sync::Arc;
use tokio::sync::Mutex;
use tauri::{AppHandle, Emitter};
use serde::Serialize;

use crate::vad::vad_worker::{VadWorker, VadRef};
use crate::stt::WhisperRef;
use crate::stt::create_whisper;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SttStatus {
    Idle,
    Recording,
    Finalizing,
}

impl Default for SttStatus {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SttResult {
    pub event: String,
    pub text: Option<String>,
    pub is_final: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranscriptEvent {
    pub text: String,
    pub is_final: bool,
}

pub struct SttCoordinator {
    vad: Option<VadRef>,
    whisper: Option<WhisperRef>,
    status: SttStatus,
    app_handle: Option<AppHandle>,
}

impl SttCoordinator {
    pub fn new() -> Self {
        Self {
            vad: None,
            whisper: None,
            status: SttStatus::Idle,
            app_handle: None,
        }
    }

    pub async fn start(&mut self, app_handle: AppHandle) -> Result<(), String> {
        if self.status != SttStatus::Idle {
            return Err("STT 已经在运行".to_string());
        }

        log::info!("启动 STT 管道");

        let vad = VadWorker::new(crate::vad::VadConfig::default())
            .await
            .map_err(|e| format!("创建 VAD Worker 失败: {}", e))?;
        let vad_ref = Arc::new(Mutex::new(vad));

        let whisper = create_whisper(None, Some("zh"))
            .await
            .map_err(|e| format!("创建 Whisper 失败: {}", e))?;

        self.vad = Some(vad_ref);
        self.whisper = Some(whisper);
        self.status = SttStatus::Recording;
        self.app_handle = Some(app_handle);

        log::info!("[STT] STT 管道已启动");
        log::info!("===========初始化完毕===========");
        Ok(())
    }

    pub async fn stop(&mut self) -> Result<(), String> {
        if self.status == SttStatus::Idle {
            return Ok(());
        }

        log::info!("停止 STT 管道");

        self.status = SttStatus::Finalizing;

        let _ = self.app_handle.as_ref().map(|h| h.emit("stt-finalizing", ()));

        if let Some(whisper) = self.whisper.take() {
            let mut whisper_worker = whisper.lock().await;

            match whisper_worker.transcribe().await {
                Ok(text) if !text.is_empty() => {
                    log::info!("[STT] 最终转录结果: {}", text);
                    let _ = self.app_handle.as_ref().map(|h| h.emit("stt-transcript", &TranscriptEvent {
                        text,
                        is_final: true,
                    }));
                }
                Ok(_) => {
                    log::info!("[STT] 最终转录无内容");
                }
                Err(e) => {
                    log::error!("[STT] 最终转录失败: {}", e);
                }
            }
        }

        if let Some(vad) = self.vad.take() {
            let mut vad_worker = vad.lock().await;
            vad_worker.stop();
        }

        self.status = SttStatus::Idle;

        let _ = self.app_handle.as_ref().map(|h| h.emit("stt-complete", ()));

        log::info!("STT 管道已停止");
        Ok(())
    }

    pub fn status(&self) -> SttStatus {
        self.status
    }

    pub async fn process_audio(&mut self, audio_data: &[f32], _sample_rate: u32) -> Result<(), String> {
        if self.status != SttStatus::Recording {
            return Err("STT 未在录音状态".to_string());
        }

        log::info!("[STT] process_audio 收到 {} 样本", audio_data.len());

        const VAD_CHUNK_SIZE: usize = 512;
        const VAD_THRESHOLD: f32 = 0.6;

        let mut max_speech_prob = 0.0f32;
        let mut has_speech = false;

        {
            let mut vad_worker = self.vad.as_ref().ok_or("VAD 未初始化")?.lock().await;

            for chunk_start in (0..audio_data.len()).step_by(VAD_CHUNK_SIZE) {
                let chunk_end = (chunk_start + VAD_CHUNK_SIZE).min(audio_data.len());
                let chunk = &audio_data[chunk_start..chunk_end];

                if chunk.len() < VAD_CHUNK_SIZE {
                    let mut padded_chunk = [0.0f32; VAD_CHUNK_SIZE];
                    padded_chunk[..chunk.len()].copy_from_slice(chunk);
                    vad_worker.send_audio(&padded_chunk).await?;
                } else {
                    vad_worker.send_audio(chunk).await?;
                }

                match vad_worker.receive_result().await {
                    Ok(Some(output)) => {
                        log::debug!("[VAD] 块 {} 结果: speech={}, prob={:.2}", chunk_start / VAD_CHUNK_SIZE, output.speech, output.prob);
                        if output.prob > max_speech_prob {
                            max_speech_prob = output.prob;
                        }
                        if output.speech {
                            has_speech = true;
                        }
                    }
                    Ok(None) => {
                        log::debug!("[VAD] receive_result 返回 None");
                    }
                    Err(e) => {
                        log::error!("[VAD] 接收结果失败: {}", e);
                    }
                }
            }
        }

        let is_speech = max_speech_prob > VAD_THRESHOLD;
        log::info!("[VAD] 综合检测结果: is_speech={}, max_prob={:.2}, has_speech={}", is_speech, max_speech_prob, has_speech);

        if let Some(whisper) = &self.whisper {
            let mut whisper_worker = whisper.lock().await;
            whisper_worker.process_audio(audio_data, is_speech)
                .map_err(|e| format!("发送音频到 Whisper 失败: {}", e))?;
        }

        Ok(())
    }
}

impl Default for SttCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

pub type SttCoordinatorRef = Arc<Mutex<SttCoordinator>>;
