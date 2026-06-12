use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

pub struct AppState {
    pub speaking: AtomicBool,
    pub interrupt_flag: AtomicBool,
    pub listening: AtomicBool,
    pub processing: AtomicBool,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            speaking: AtomicBool::new(false),
            interrupt_flag: AtomicBool::new(false),
            listening: AtomicBool::new(false),
            processing: AtomicBool::new(false),
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking.load(Ordering::SeqCst)
    }

    pub fn set_speaking(&self, value: bool) {
        self.speaking.store(value, Ordering::SeqCst);
    }

    pub fn is_interrupted(&self) -> bool {
        self.interrupt_flag.load(Ordering::SeqCst)
    }

    pub fn set_interrupt(&self, value: bool) {
        self.interrupt_flag.store(value, Ordering::SeqCst);
    }

    pub fn is_listening(&self) -> bool {
        self.listening.load(Ordering::SeqCst)
    }

    pub fn set_listening(&self, value: bool) {
        self.listening.store(value, Ordering::SeqCst);
    }

    pub fn is_processing(&self) -> bool {
        self.processing.load(Ordering::SeqCst)
    }

    pub fn set_processing(&self, value: bool) {
        self.processing.store(value, Ordering::SeqCst);
    }

    pub fn trigger_interrupt(&self) {
        self.set_interrupt(true);
        self.set_speaking(false);
        self.set_processing(false);
    }

    pub fn clear_interrupt(&self) {
        self.set_interrupt(false);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

pub type AppStateRef = Arc<AppState>;

#[derive(Clone, Debug)]
pub struct AudioFrame {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Clone, Debug)]
pub enum VadEvent {
    SpeechStart,
    SpeechFrame(AudioFrame),
    SpeechEnd,
}

#[derive(Clone, Debug)]
pub enum TranscriptEvent {
    Partial(String),
    Final(String),
}

#[derive(Clone, Debug)]
pub enum LlmEvent {
    Token(String),
    Reasoning(String),
    GenerationEnd(u64),
    Error(String),
}

#[derive(Clone, Debug)]
pub enum TtsEvent {
    AudioChunk(Vec<u8>),
    End,
    Error(String),
}

#[derive(Clone, Debug)]
pub struct SpeakableSentence {
    pub text: String,
    pub is_final: bool,
}

pub struct Channels {
    pub audio_tx: mpsc::Sender<AudioFrame>,
    pub audio_rx: Option<mpsc::Receiver<AudioFrame>>,
    pub vad_tx: mpsc::Sender<VadEvent>,
    pub vad_rx: Option<mpsc::Receiver<VadEvent>>,
    pub stt_tx: mpsc::Sender<TranscriptEvent>,
    pub stt_rx: Option<mpsc::Receiver<TranscriptEvent>>,
    pub llm_tx: mpsc::Sender<LlmEvent>,
    pub llm_rx: Option<mpsc::Receiver<LlmEvent>>,
    pub tts_tx: mpsc::Sender<TtsEvent>,
    pub tts_rx: Option<mpsc::Receiver<TtsEvent>>,
    pub sentence_tx: mpsc::Sender<SpeakableSentence>,
    pub sentence_rx: Option<mpsc::Receiver<SpeakableSentence>>,
}

impl Channels {
    pub fn new(buffer_size: usize) -> Self {
        let (audio_tx, audio_rx) = mpsc::channel(buffer_size);
        let (vad_tx, vad_rx) = mpsc::channel(buffer_size);
        let (stt_tx, stt_rx) = mpsc::channel(buffer_size);
        let (llm_tx, llm_rx) = mpsc::channel(buffer_size);
        let (tts_tx, tts_rx) = mpsc::channel(buffer_size);
        let (sentence_tx, sentence_rx) = mpsc::channel(buffer_size);

        Self {
            audio_tx,
            audio_rx: Some(audio_rx),
            vad_tx,
            vad_rx: Some(vad_rx),
            stt_tx,
            stt_rx: Some(stt_rx),
            llm_tx,
            llm_rx: Some(llm_rx),
            tts_tx,
            tts_rx: Some(tts_rx),
            sentence_tx,
            sentence_rx: Some(sentence_rx),
        }
    }
}

pub struct PipelineState {
    pub app_state: AppStateRef,
    pub channels: Channels,
}

impl PipelineState {
    pub fn new(buffer_size: usize) -> Self {
        Self {
            app_state: Arc::new(AppState::new()),
            channels: Channels::new(buffer_size),
        }
    }
}
