use std::sync::Arc;
use tokio::sync::Mutex;
use tauri::{AppHandle, Emitter};

use crate::app_state::{AppStateRef, PipelineState, TtsEvent, TranscriptEvent};
use crate::audio::{AudioInput, AudioInputConfig, AudioOutput, AudioOutputConfig};
use crate::vad::{VadProcessor, VadRef, create_vad};
use crate::stt::{WhisperWorker, SttProcessor, create_whisper};
use crate::llm::{OllamaStream, LlmProcessor, create_ollama};
use crate::tts::{TtsProcessor, VoiceManager, create_voice_manager};
use crate::pipeline::{SentenceChunker, ChunkerProcessor, create_sentence_chunker};
use crate::control::{InterruptController, create_interrupt_controller};

pub struct PipelineCoordinator {
    pipeline_state: PipelineState,
    audio_input: Option<Arc<Mutex<AudioInput>>>,
    audio_output: Option<Arc<Mutex<AudioOutput>>>,
    pub vad: Option<VadRef>,
    pub whisper: Option<Arc<Mutex<WhisperWorker>>>,
    ollama: Option<OllamaStream>,
    voice_manager: Option<VoiceManager>,
    sentence_chunker: Option<SentenceChunker>,
    interrupt_controller: Option<InterruptController>,
    app_handle: Option<AppHandle>,
    running: bool,
}

impl PipelineCoordinator {
    pub fn new(buffer_size: usize) -> Self {
        Self {
            pipeline_state: PipelineState::new(buffer_size),
            audio_input: None,
            audio_output: None,
            vad: None,
            whisper: None,
            ollama: None,
            voice_manager: None,
            sentence_chunker: None,
            interrupt_controller: None,
            app_handle: None,
            running: false,
        }
    }

    pub fn set_app_handle(&mut self, app_handle: AppHandle) {
        self.app_handle = Some(app_handle);
    }

    pub async fn initialize(&mut self) -> Result<(), String> {
        log::info!("初始化语音管道协调器");

        self.initialize_voice_manager()?;
        self.initialize_audio()?;
        self.initialize_vad().await?;
        self.initialize_stt().await?;
        self.initialize_llm()?;
        self.initialize_sentence_chunker()?;
        self.initialize_interrupt_controller()?;

        log::info!("语音管道初始化完成");
        Ok(())
    }

    fn initialize_voice_manager(&mut self) -> Result<(), String> {
        let voice_manager = create_voice_manager();
        self.voice_manager = Some(voice_manager);
        Ok(())
    }

    fn initialize_audio(&mut self) -> Result<(), String> {
        let input_config = AudioInputConfig::default();
        let audio_input = AudioInput::new(input_config)
            .map_err(|e| format!("初始化音频输入失败: {}", e))?;
        
        let output_config = AudioOutputConfig::default();
        let audio_output = AudioOutput::new(output_config)
            .map_err(|e| format!("初始化音频输出失败: {}", e))?;
        
        self.audio_input = Some(Arc::new(Mutex::new(audio_input)));
        self.audio_output = Some(Arc::new(Mutex::new(audio_output)));
        Ok(())
    }

    async fn initialize_vad(&mut self) -> Result<(), String> {
        let vad = create_vad(None, None)
            .await
            .map_err(|e| format!("初始化 VAD 失败: {}", e))?;
        self.vad = Some(vad);
        Ok(())
    }

    async fn initialize_stt(&mut self) -> Result<(), String> {
        let whisper = create_whisper(None, Some("zh"))
            .await
            .map_err(|e| format!("初始化 STT 失败: {}", e))?;
        self.whisper = Some(whisper);
        Ok(())
    }

    fn initialize_llm(&mut self) -> Result<(), String> {
        let ollama = create_ollama(None);
        self.ollama = Some(ollama);
        Ok(())
    }

    fn initialize_sentence_chunker(&mut self) -> Result<(), String> {
        let chunker = create_sentence_chunker(None);
        self.sentence_chunker = Some(chunker);
        Ok(())
    }

    fn initialize_interrupt_controller(&mut self) -> Result<(), String> {
        let controller = create_interrupt_controller(self.pipeline_state.app_state.clone());
        self.interrupt_controller = Some(controller);
        Ok(())
    }

    pub async fn start(&mut self) -> Result<(), String> {
        if self.running {
            return Err("管道已经在运行".to_string());
        }

        log::info!("启动语音管道");

        self.start_audio()?;
        self.start_processors().await;
        
        self.running = true;
        log::info!("语音管道已启动");
        Ok(())
    }

    fn start_audio(&mut self) -> Result<(), String> {
        if let Some(audio_input) = &self.audio_input {
            let mut input = audio_input.try_lock()
                .map_err(|e| format!("获取音频输入锁失败: {}", e))?;
            input.start(self.pipeline_state.channels.audio_tx.clone())
                .map_err(|e| format!("启动音频输入失败: {}", e))?;
        }

        if let Some(audio_output) = &self.audio_output {
            let mut output = audio_output.try_lock()
                .map_err(|e| format!("获取音频输出锁失败: {}", e))?;
            output.start()
                .map_err(|e| format!("启动音频输出失败: {}", e))?;
        }

        Ok(())
    }

    async fn start_processors(&mut self) {
        let app_state = self.pipeline_state.app_state.clone();
        let channels = &mut self.pipeline_state.channels;

        if let Some(vad) = self.vad.take() {
            let mut vad_processor = VadProcessor::new(vad);
            let audio_rx = channels.audio_rx.take().unwrap();
            let vad_tx = channels.vad_tx.clone();
            let interrupt_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
            
            tokio::spawn(async move {
                vad_processor.run(audio_rx, vad_tx, interrupt_flag).await;
            });
        }

        if let Some(whisper) = self.whisper.take() {
            let mut stt_processor = SttProcessor::new(whisper);
            let vad_rx = channels.vad_rx.take().unwrap();
            let stt_tx = channels.stt_tx.clone();
            let app_handle = self.app_handle.clone();
            
            tokio::spawn(async move {
                let mut local_stt_tx = stt_tx;
                
                if let Some(handle) = app_handle {
                    let (local_tx, mut local_rx) = tokio::sync::mpsc::channel::<TranscriptEvent>(100);
                    local_stt_tx = local_tx;
                    
                    tokio::spawn(async move {
                        while let Some(event) = local_rx.recv().await {
                            match event {
                                TranscriptEvent::Final(text) => {
                                    let _ = handle.emit("stt-transcript", &text);
                                }
                                TranscriptEvent::Partial(text) => {
                                    let _ = handle.emit("stt-transcript-partial", &text);
                                }
                            }
                        }
                    });
                }
                
                stt_processor.run(vad_rx, local_stt_tx).await;
            });
        }

        if let Some(ollama) = &self.ollama {
            let ollama_ref = Arc::new(ollama.clone());
            let mut llm_processor = LlmProcessor::new(ollama_ref);
            let stt_rx = channels.stt_rx.take().unwrap();
            let llm_tx = channels.llm_tx.clone();
            let app_state_clone = app_state.clone();
            
            tokio::spawn(async move {
                llm_processor.run(stt_rx, llm_tx, app_state_clone).await;
            });
        }

        if let Some(chunker) = self.sentence_chunker.take() {
            let chunker_ref = Arc::new(tokio::sync::Mutex::new(chunker));
            let mut chunker_processor = ChunkerProcessor::new(chunker_ref);
            let llm_rx = channels.llm_rx.take().unwrap();
            let sentence_tx = channels.sentence_tx.clone();
            
            tokio::spawn(async move {
                chunker_processor.run(llm_rx, sentence_tx).await;
            });
        }

        if let Some(voice_manager) = &self.voice_manager {
            if let Some(worker) = voice_manager.get_active_worker() {
                let mut tts_processor = TtsProcessor::new(worker);
                let sentence_rx = channels.sentence_rx.take().unwrap();
                let tts_tx = channels.tts_tx.clone();
                let app_state_clone = app_state.clone();
                let app_handle = self.app_handle.clone();
                
                tokio::spawn(async move {
                    let mut local_tts_tx = tts_tx;
                    
                    if let Some(handle) = app_handle {
                        let (local_tx, mut local_rx) = tokio::sync::mpsc::channel::<TtsEvent>(100);
                        local_tts_tx = local_tx;
                        
                        tokio::spawn(async move {
                            while let Some(event) = local_rx.recv().await {
                                match event {
                                    TtsEvent::AudioChunk(chunk) => {
                                        let _ = handle.emit("tts-audio-chunk", &chunk);
                                    }
                                    TtsEvent::End => {
                                        let _ = handle.emit("tts-end", ());
                                    }
                                    TtsEvent::Error(e) => {
                                        let _ = handle.emit("tts-error", &e);
                                    }
                                }
                            }
                        });
                    }
                    
                    tts_processor.run(sentence_rx, local_tts_tx, app_state_clone).await;
                });
            }
        }

        // 暂时注释掉 InterruptController，因为它不是 Send
        // if let Some(controller) = &mut self.interrupt_controller {
        //     let vad_rx = channels.vad_tx.subscribe();
        //     
        //     tokio::spawn(async move {
        //         controller.run(vad_rx).await;
        //     });
        // }
    }

    pub async fn stop(&mut self) {
        log::info!("停止语音管道");

        if let Some(audio_input) = &self.audio_input {
            let mut input = audio_input.lock().await;
            input.stop();
        }

        if let Some(audio_output) = &self.audio_output {
            let mut output = audio_output.lock().await;
            output.stop();
        }

        if let Some(voice_manager) = &mut self.voice_manager {
            voice_manager.stop_all_workers();
        }

        self.running = false;
        log::info!("语音管道已停止");
    }

    pub async fn warm_up(&mut self) -> Result<(), String> {
        log::info!("预热语音管道");

        if let Some(ollama) = &self.ollama {
            ollama.warm_model().await
                .map_err(|e| format!("预热 LLM 失败: {}", e))?;
        }

        if let Some(voice_manager) = &mut self.voice_manager {
            voice_manager.start_all_workers()
                .map_err(|e| format!("启动语音 worker 失败: {}", e))?;
        }

        log::info!("语音管道预热完成");
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn app_state(&self) -> AppStateRef {
        self.pipeline_state.app_state.clone()
    }

    pub fn voice_manager(&mut self) -> Option<&mut VoiceManager> {
        self.voice_manager.as_mut()
    }

    pub fn switch_voice(&mut self, voice_name: &str) -> Result<(), String> {
        if let Some(voice_manager) = &mut self.voice_manager {
            let voice_id = crate::tts::VoiceId { name: voice_name.to_string() };
            voice_manager.set_active_voice(&voice_id)
        } else {
            Err("语音管理器未初始化".to_string())
        }
    }

    pub fn list_voices(&self) -> Vec<crate::tts::Voice> {
        if let Some(voice_manager) = &self.voice_manager {
            voice_manager.list_voices()
        } else {
            Vec::new()
        }
    }

    pub async fn test_pipeline(&mut self) -> Result<(), String> {
        log::info!("测试语音管道");

        if let Some(ollama) = &self.ollama {
            let response = ollama.generate_sync("你好").await
                .map_err(|e| format!("测试 LLM 失败: {}", e))?;
            log::info!("LLM 测试响应: {}", response);
        }

        if let Some(voice_manager) = &self.voice_manager {
            if let Some(worker) = voice_manager.get_active_worker() {
                let mut worker = worker.lock().unwrap();
                if !worker.is_running() {
                    worker.start()
                        .map_err(|e| format!("启动 TTS worker 失败: {}", e))?;
                }
            }
        }

        log::info!("语音管道测试完成");
        Ok(())
    }
}

pub type PipelineCoordinatorRef = Arc<std::sync::Mutex<PipelineCoordinator>>;

pub async fn create_and_initialize_pipeline(buffer_size: usize) -> Result<PipelineCoordinator, String> {
    let mut coordinator = PipelineCoordinator::new(buffer_size);
    coordinator.initialize().await?;
    coordinator.warm_up().await?;
    Ok(coordinator)
}

pub async fn start_pipeline(coordinator: &mut PipelineCoordinator) -> Result<(), String> {
    coordinator.start().await
}

pub async fn stop_pipeline(coordinator: &mut PipelineCoordinator) {
    coordinator.stop().await
}

pub fn get_pipeline_status(coordinator: &PipelineCoordinator) -> serde_json::Value {
    serde_json::json!({
        "running": coordinator.is_running(),
        "voices": coordinator.list_voices(),
        "app_state": {
            "speaking": coordinator.app_state().is_speaking(),
            "listening": coordinator.app_state().is_listening(),
            "processing": coordinator.app_state().is_processing(),
        }
    })
}