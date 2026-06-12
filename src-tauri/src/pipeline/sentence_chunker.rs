use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::time::Duration;

use crate::app_state::{LlmEvent, SpeakableSentence};

pub struct SentenceChunkerConfig {
    pub sentence_endings: Vec<char>,
    pub timeout_ms: u64,
    pub max_chunk_size: usize,
}

impl Default for SentenceChunkerConfig {
    fn default() -> Self {
        Self {
            sentence_endings: vec!['。', '.', '!', '！', '?', '？'],
            timeout_ms: 400,
            max_chunk_size:100,
        }
    }
}

pub struct SentenceChunker {
    config: SentenceChunkerConfig,
    buffer: String,
    last_token_time: std::time::Instant,
}

impl SentenceChunker {
    pub fn new(config: SentenceChunkerConfig) -> Self {
        Self {
            config,
            buffer: String::new(),
            last_token_time: std::time::Instant::now(),
        }
    }

    pub fn process_token(&mut self, token: &str) -> Vec<SpeakableSentence> {
        self.buffer.push_str(token);
        self.last_token_time = std::time::Instant::now();
        
        self.check_and_split(false)
    }

    pub fn process_end(&mut self) -> Vec<SpeakableSentence> {
        let mut sentences = self.check_and_split(true);
        
        if !self.buffer.is_empty() {
            sentences.push(SpeakableSentence {
                text: self.buffer.clone(),
                is_final: true,
            });
            self.buffer.clear();
        }
        
        sentences
    }

    pub fn check_timeout(&mut self) -> Vec<SpeakableSentence> {
        let elapsed = self.last_token_time.elapsed().as_millis() as u64;
        if elapsed >= self.config.timeout_ms && !self.buffer.is_empty() {
            let sentences = self.check_and_split(false);
            if !sentences.is_empty() {
                return sentences;
            }
            
            let sentence = SpeakableSentence {
                text: self.buffer.clone(),
                is_final: false,
            };
            self.buffer.clear();
            vec![sentence]
        } else {
            Vec::new()
        }
    }

    fn check_and_split(&mut self, is_final: bool) -> Vec<SpeakableSentence> {
        let mut sentences = Vec::new();
        let mut start = 0;
        
        for (i, c) in self.buffer.chars().enumerate() {
            if self.config.sentence_endings.contains(&c) {
                let sentence_text = self.buffer[start..=i].trim().to_string();
                if !sentence_text.is_empty() {
                    sentences.push(SpeakableSentence {
                        text: sentence_text,
                        is_final,
                    });
                }
                start = i + 1;
            }
        }
        
        if start > 0 {
            self.buffer = self.buffer[start..].to_string();
        }
        
        if self.buffer.len() > self.config.max_chunk_size {
            let sentence_text = self.buffer.clone();
            self.buffer.clear();
            sentences.push(SpeakableSentence {
                text: sentence_text,
                is_final: is_final,
            });
        }
        
        sentences
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
        self.last_token_time = std::time::Instant::now();
    }

    pub fn buffer_len(&self) -> usize {
        self.buffer.len()
    }

    pub fn set_timeout(&mut self, timeout_ms: u64) {
        self.config.timeout_ms = timeout_ms;
    }

    pub fn set_max_chunk_size(&mut self, max_size: usize) {
        self.config.max_chunk_size = max_size;
    }
}

pub type SentenceChunkerRef = Arc<tokio::sync::Mutex<SentenceChunker>>;

pub struct ChunkerProcessor {
    chunker: SentenceChunkerRef,
    running: bool,
    timeout_interval: Duration,
}

impl ChunkerProcessor {
    pub fn new(chunker: SentenceChunkerRef) -> Self {
        Self {
            chunker,
            running: false,
            timeout_interval: Duration::from_secs(30),
        }
    }

    pub async fn run(
        &mut self,
        mut llm_rx: mpsc::Receiver<LlmEvent>,
        sentence_tx: mpsc::Sender<SpeakableSentence>,
    ) {
        self.running = true;
        log::info!("句子分块器已启动");

        let mut last_timeout_check = std::time::Instant::now();

        while self.running {
            tokio::select! {
                Some(event) = llm_rx.recv() => {
                    match event {
                        LlmEvent::Token(token) => {
                            let mut chunker = self.chunker.lock().await;
                            let sentences = chunker.process_token(&token);
                            
                            for sentence in sentences {
                                if sentence_tx.send(sentence).await.is_err() {
                                    log::error!("发送句子失败");
                                    break;
                                }
                            }
                        }
                        LlmEvent::Reasoning(_) => {
                            // 思考过程不参与分句，直接忽略
                        }
                        LlmEvent::GenerationEnd(_) => {
                            let mut chunker = self.chunker.lock().await;
                            let sentences = chunker.process_end();
                            
                            for sentence in sentences {
                                if sentence_tx.send(sentence).await.is_err() {
                                    log::error!("发送句子失败");
                                    break;
                                }
                            }
                        }
                        LlmEvent::Error(e) => {
                            log::error!("LLM 错误: {}", e);
                        }
                    }
                }
                _ = tokio::time::sleep(self.timeout_interval) => {
                    if last_timeout_check.elapsed().as_millis() >= 50 {
                        let mut chunker = self.chunker.lock().await;
                        let sentences = chunker.check_timeout();
                        
                        for sentence in sentences {
                            if sentence_tx.send(sentence).await.is_err() {
                                log::error!("发送句子失败");
                                break;
                            }
                        }
                        
                        last_timeout_check = std::time::Instant::now();
                    }
                }
            }
        }

        log::info!("句子分块器已停止");
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

pub fn create_sentence_chunker(config: Option<SentenceChunkerConfig>) -> SentenceChunker {
    let cfg = config.unwrap_or_default();
    SentenceChunker::new(cfg)
}

pub fn split_text_into_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();
    
    for c in text.chars() {
        current.push(c);
        if ['.', '。', '!', '！', '?', '？'].contains(&c) {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_string());
            }
            current.clear();
        }
    }
    
    if !current.trim().is_empty() {
        sentences.push(current.trim().to_string());
    }
    
    sentences
}

pub fn split_text_by_length(text: &str, max_length: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    
    for c in text.chars() {
        if current.len() + c.len_utf8() > max_length {
            chunks.push(current.clone());
            current.clear();
        }
        current.push(c);
    }
    
    if !current.is_empty() {
        chunks.push(current);
    }
    
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sentence_splitting() {
        let mut chunker = SentenceChunker::default();
        
        let tokens = vec!["今天", "天气", "很好", "。", "我们", "可以", "出去", "散步", "。"];
        let mut sentences = Vec::new();
        
        for token in tokens {
            sentences.extend(chunker.process_token(token));
        }
        
        sentences.extend(chunker.process_end());
        
        assert_eq!(sentences.len(), 2);
        assert_eq!(sentences[0].text, "今天天气很好。");
        assert_eq!(sentences[1].text, "我们可以出去散步。");
    }

    #[test]
    fn test_timeout_splitting() {
        let mut chunker = SentenceChunker::default();
        chunker.set_timeout(100);
        
        chunker.process_token("你好");
        
        std::thread::sleep(std::time::Duration::from_millis(150));
        
        let sentences = chunker.check_timeout();
        assert_eq!(sentences.len(), 1);
        assert_eq!(sentences[0].text, "你好");
    }

    #[test]
    fn test_max_chunk_size() {
        let config = SentenceChunkerConfig {
            max_chunk_size: 5,
            ..Default::default()
        };
        let mut chunker = SentenceChunker::new(config);
        
        let tokens = vec!["1234567890"];
        let mut sentences = Vec::new();
        
        for token in tokens {
            sentences.extend(chunker.process_token(token));
        }
        
        assert_eq!(sentences.len(), 1);
        assert_eq!(sentences[0].text, "1234567890");
    }
}