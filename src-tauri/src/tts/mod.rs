pub mod piper_worker;
pub mod voice_manager;

pub use piper_worker::{
    PiperWorker, PiperConfig, TtsProcessor, PiperWorkerRef,
    create_piper_worker, test_piper_connection, list_available_voices, find_voice_model,
};

pub use voice_manager::{
    VoiceManager, Voice, VoiceId, VoiceManagerRef,
    create_voice_manager, detect_available_voices, validate_voice_model,
};
