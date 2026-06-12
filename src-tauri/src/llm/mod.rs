pub mod ollama_stream;

pub use ollama_stream::{
    OllamaStream, OllamaConfig, LlmProcessor, OllamaRef,
    create_ollama, check_ollama_health, build_prompt, DEFAULT_SYSTEM_PROMPT,
    LlmError, validate_config, Message,
};
