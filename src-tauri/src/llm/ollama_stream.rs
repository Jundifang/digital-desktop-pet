use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::time::{timeout, Duration};
use futures_util::stream::StreamExt;

use crate::app_state::{LlmEvent, TranscriptEvent};

/// LLM 错误类型
#[derive(Debug)]
pub enum LlmError {
    ApiError(String),
    NetworkError(String),
    TimeoutError,
    CancellationError,
    Other(String),
}

pub const DEFAULT_SYSTEM_PROMPT: &str = "你是一个智能桌宠助手，请简要思考，限制在 5 个步骤以内，不要过度分析，直接给出结论。";

#[derive(Serialize, Debug)]
pub struct OllamaRequest {
    pub model: String,
    pub prompt: String,
    pub stream: bool,
    pub options: Option<OllamaOptions>,
}

#[derive(Serialize, Debug)]
pub struct OllamaOptions {
    pub temperature: f32,
    pub top_p: f32,
    pub max_tokens: usize,
}

#[derive(Deserialize, Debug)]
pub struct OllamaResponse {
    pub model: String,
    pub created_at: String,
    pub response: String,
    pub done: bool,
    pub context: Option<Vec<f32>>,
    pub total_duration: Option<u64>,
    pub load_duration: Option<u64>,
    pub prompt_eval_count: Option<usize>,
    pub prompt_eval_duration: Option<u64>,
    pub eval_count: Option<usize>,
    pub eval_duration: Option<u64>,
}

#[derive(Deserialize, Debug)]
pub struct OllamaError {
    pub error: String,
}

/// 聊天消息结构体
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Message {
    pub role: String,
    pub content: String,
}

/// Ollama Chat API 请求结构体
#[derive(Serialize, Debug)]
pub struct OllamaChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub stream: bool,
    pub options: Option<OllamaOptions>,
    pub system: Option<String>,
    pub think: Option<bool>,
}

/// Ollama Chat API 响应结构体
#[derive(Deserialize, Debug)]
pub struct OllamaChatResponse {
    pub model: String,
    pub created_at: String,
    pub message: Option<ChatMessageResponse>,
    pub done: bool,
    pub total_duration: Option<u64>,
    pub load_duration: Option<u64>,
    pub prompt_eval_count: Option<usize>,
    pub prompt_eval_duration: Option<u64>,
    pub eval_count: Option<usize>,
    pub eval_duration: Option<u64>,
}

/// Chat API 消息响应
#[derive(Deserialize, Debug)]
pub struct ChatMessageResponse {
    pub role: String,
    pub content: String,
    pub thinking: Option<String>,
}

#[derive(Clone)]
pub struct OllamaConfig {
    pub endpoint: String,
    pub model: String,
    pub temperature: f32,
    pub top_p: f32,
    pub max_tokens: usize,
    pub timeout_ms: u64,
}

impl Default for OllamaConfig {
    fn default() -> Self {
        Self {
            endpoint: "http://localhost:11434/api/generate".to_string(),
            model: "qwen3:0.6b".to_string(),
            temperature: 0.7,
            top_p: 0.9,
            max_tokens: 8192,
            timeout_ms: 30000,
        }
    }
}

#[derive(Clone)]
pub struct OllamaStream {
    client: Arc<Client>,
    pub config: OllamaConfig,
}

impl OllamaStream {
    pub fn new(config: OllamaConfig) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_millis(config.timeout_ms))
            .build()
            .expect("创建 HTTP 客户端失败");

        log::info!("Ollama 客户端已初始化: {}, 模型: {}", config.endpoint, config.model);

        Self {
            client: Arc::new(client),
            config,
        }
    }

    pub async fn generate(
        &self,
        prompt: &str,
        tx: mpsc::Sender<LlmEvent>,
        cancel_flag: Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<(), String> {
        let request = OllamaRequest {
            model: self.config.model.clone(),
            prompt: prompt.to_string(),
            stream: true,
            options: Some(OllamaOptions {
                temperature: self.config.temperature,
                top_p: self.config.top_p,
                max_tokens: self.config.max_tokens,
            }),
        };

        let response = self
            .client
            .post(&self.config.endpoint)
            .header("Content-Type", "application/json")
            .body(serde_json::to_string(&request).map_err(|e| format!("序列化请求失败: {}", e))?)
            .send()
            .await
            .map_err(|e| format!("发送请求失败: {}", e))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.map_err(|e| format!("读取响应失败: {}", e))?;
            if let Ok(err) = serde_json::from_str::<OllamaError>(&body) {
                return Err(format!("Ollama 错误: {}", err.error));
            } else {
                return Err(format!("HTTP 错误: {}", status));
            }
        }

        let mut stream = response.bytes_stream();
        let mut buffer = Vec::new();

        while let Some(result) = stream.next().await {
            if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                log::info!("Ollama 生成已取消");
                return Err("生成已取消".to_string());
            }

            let chunk = result.map_err(|e| format!("读取流失败: {}", e))?;
            buffer.extend_from_slice(&chunk);

            if buffer.contains(&b'\n') {
                let lines: Vec<&[u8]> = buffer.split(|&b| b == b'\n').collect();
                let last_index = lines.len() - 1;
                let last_line = lines[last_index].to_vec();
                
                for (i, line) in lines.iter().enumerate() {
                    if i < last_index && !line.is_empty() {
                        match serde_json::from_slice::<OllamaResponse>(line) {
                            Ok(resp) => {
                                if !resp.response.is_empty() {
                                    if tx.send(LlmEvent::Token(resp.response)).await.is_err() {
                                        return Err("发送 LLM 事件失败".to_string());
                                    }
                                }
                                if resp.done {
                                    if tx.send(LlmEvent::GenerationEnd(0)).await.is_err() {
                                        return Err("发送生成结束事件失败".to_string());
                                    }
                                    return Ok(());
                                }
                            }
                            Err(e) => {
                                log::error!("解析 Ollama 响应失败: {}", e);
                            }
                        }
                    }
                }
                
                buffer = last_line;
            }
        }

        Err("Ollama 流意外结束".to_string())
    }

    pub async fn generate_sync(&self, prompt: &str) -> Result<String, String> {
        let request = OllamaRequest {
            model: self.config.model.clone(),
            prompt: prompt.to_string(),
            stream: false,
            options: Some(OllamaOptions {
                temperature: self.config.temperature,
                top_p: self.config.top_p,
                max_tokens: self.config.max_tokens,
            }),
        };

        let response = timeout(
            Duration::from_millis(self.config.timeout_ms),
            self.client.post(&self.config.endpoint)
                .header("Content-Type", "application/json")
                .body(serde_json::to_string(&request).unwrap())
                .send(),
        )
        .await
        .map_err(|e| format!("请求超时: {}", e))?
        .map_err(|e| format!("发送请求失败: {}", e))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.map_err(|e| format!("读取响应失败: {}", e))?;
            if let Ok(err) = serde_json::from_str::<OllamaError>(&body) {
                return Err(format!("Ollama 错误: {}", err.error));
            } else {
                return Err(format!("HTTP 错误: {}", status));
            }
        }

        let body = response.text().await.map_err(|e| format!("读取响应失败: {}", e))?;
        let resp: OllamaResponse = serde_json::from_str(&body)
            .map_err(|e| format!("解析响应失败: {}", e))?;

        Ok(resp.response)
    }

    pub async fn check_connection(&self) -> Result<bool, String> {
        let health_endpoint = self.config.endpoint.replace("/api/generate", "/api/tags");
        
        let response = self
            .client
            .get(&health_endpoint)
            .send()
            .await
            .map_err(|e| format!("健康检查失败: {}", e))?;

        Ok(response.status().is_success())
    }

    pub async fn warm_model(&self) -> Result<(), String> {
        let warm_prompt = "你好";
        let (tx, mut rx) = mpsc::channel(10);
        let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let self_clone = self.clone();

        let _handle = tokio::spawn(async move {
            let _ = self_clone.generate(warm_prompt, tx, cancel_flag).await;
        });

        tokio::time::sleep(Duration::from_secs(2)).await;
        
        match rx.recv().await {
            Some(LlmEvent::Token(_)) | Some(LlmEvent::GenerationEnd(_)) => {
                log::info!("Ollama 模型预热成功");
                Ok(())
            }
            Some(LlmEvent::Error(e)) => Err(format!("模型预热失败: {}", e)),
            Some(_) => {
                // 其他事件也视为成功
                log::info!("Ollama 模型预热成功");
                Ok(())
            }
            None => Err("模型预热超时".to_string()),
        }
    }

    /// 聊天 API 方法
    /// 使用 /api/chat 端点，支持 think 参数和 reasoning 字段
    pub async fn chat(
        &self,
        messages: &[Message],
        system_prompt: Option<&str>,
        tx: mpsc::Sender<LlmEvent>,
        cancel_flag: Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<(), String> {
        let chat_endpoint = self.config.endpoint.replace("/api/generate", "/api/chat");
        
        let request = OllamaChatRequest {
            model: self.config.model.clone(),
            messages: messages.to_vec(),
            stream: true,
            options: Some(OllamaOptions {
                temperature: self.config.temperature,
                top_p: self.config.top_p,
                max_tokens: self.config.max_tokens,
            }),
            system: system_prompt.map(|s| s.to_string()),
            think: Some(true),  // 启用思考过程
        };

        log::debug!("发送 Chat API 请求: {:?}", request);

        let response = self
            .client
            .post(&chat_endpoint)
            .header("Content-Type", "application/json")
            .body(serde_json::to_string(&request).map_err(|e| format!("序列化请求失败: {}", e))?)
            .send()
            .await
            .map_err(|e| format!("发送请求失败: {}", e))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.map_err(|e| format!("读取响应失败: {}", e))?;
            if let Ok(err) = serde_json::from_str::<OllamaError>(&body) {
                return Err(format!("Ollama 错误: {}", err.error));
            } else {
                return Err(format!("HTTP 错误: {}", status));
            }
        }

        let mut stream = response.bytes_stream();
        let mut buffer = Vec::new();

        while let Some(result) = stream.next().await {
            if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                log::info!("Ollama 生成已取消");
                return Err("生成已取消".to_string());
            }

            let chunk = result.map_err(|e| format!("读取流失败: {}", e))?;
            buffer.extend_from_slice(&chunk);

            if buffer.contains(&b'\n') {
                let lines: Vec<&[u8]> = buffer.split(|&b| b == b'\n').collect();
                let last_index = lines.len() - 1;
                let last_line = lines[last_index].to_vec();
                
                for (i, line) in lines.iter().enumerate() {
                    if i < last_index && !line.is_empty() {
                        log::debug!("收到 Ollama 响应行: {}", String::from_utf8_lossy(line));
                        match serde_json::from_slice::<OllamaChatResponse>(line) {
                            Ok(resp) => {
                                log::debug!("解析后的响应: {:?}", resp);
                                if let Some(message) = resp.message {
                                    log::debug!("消息内容: content={}, thinking={:?}", message.content, message.thinking);
                                    if !message.content.is_empty() {
                                        if tx.send(LlmEvent::Token(message.content)).await.is_err() {
                                            return Err("发送 LLM 事件失败".to_string());
                                        }
                                    }
                                    // 处理思考过程
                                    if let Some(reasoning) = message.thinking {
                                        log::debug!("收到思考过程: {}", reasoning);
                                        if tx.send(LlmEvent::Reasoning(reasoning)).await.is_err() {
                                            return Err("发送思考过程事件失败".to_string());
                                        }
                                    }
                                }
                                if resp.done {
                                    log::debug!("生成完成");
                                    if tx.send(LlmEvent::GenerationEnd(0)).await.is_err() {
                                        return Err("发送生成结束事件失败".to_string());
                                    }
                                    return Ok(());
                                }
                            }
                            Err(e) => {
                                log::error!("解析 Ollama 响应失败: {}", e);
                            }
                        }
                    }
                }
                
                buffer = last_line;
            }
        }

        Err("Ollama 流意外结束".to_string())
    }

    pub fn set_model(&mut self, model: String) {
        self.config.model = model;
    }

    pub fn set_temperature(&mut self, temperature: f32) {
        self.config.temperature = temperature.clamp(0.0, 1.0);
    }

    pub fn get_model(&self) -> &str {
        &self.config.model
    }

    /// 同步聊天 API 方法
    pub async fn chat_sync(
        &self,
        messages: &[Message],
        system_prompt: Option<&str>,
    ) -> Result<String, String> {
        let chat_endpoint = self.config.endpoint.replace("/api/generate", "/api/chat");
        
        let request = OllamaChatRequest {
            model: self.config.model.clone(),
            messages: messages.to_vec(),
            stream: false,
            options: Some(OllamaOptions {
                temperature: self.config.temperature,
                top_p: self.config.top_p,
                max_tokens: self.config.max_tokens,
            }),
            system: system_prompt.map(|s| s.to_string()),
            think: Some(true),
        };

        log::debug!("发送同步 Chat API 请求: {:?}", request);

        let response = self
            .client
            .post(&chat_endpoint)
            .header("Content-Type", "application/json")
            .body(serde_json::to_string(&request).map_err(|e| format!("序列化请求失败: {}", e))?)
            .send()
            .await
            .map_err(|e| format!("发送请求失败: {}", e))?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.map_err(|e| format!("读取响应失败: {}", e))?;
            if let Ok(err) = serde_json::from_str::<OllamaError>(&body) {
                return Err(format!("Ollama 错误: {}", err.error));
            } else {
                return Err(format!("HTTP 错误: {}", status));
            }
        }

        let body = response.text().await.map_err(|e| format!("读取响应失败: {}", e))?;
        let resp: OllamaChatResponse = serde_json::from_str(&body)
            .map_err(|e| format!("解析响应失败: {}", e))?;

        if let Some(message) = resp.message {
            Ok(message.content)
        } else {
            Err("未收到消息内容".to_string())
        }
    }
}

pub type OllamaRef = Arc<OllamaStream>;

pub struct LlmProcessor {
    ollama: OllamaRef,
    running: bool,
}

impl LlmProcessor {
    pub fn new(ollama: OllamaRef) -> Self {
        Self {
            ollama,
            running: false,
        }
    }

    pub async fn run(
        &mut self,
        mut stt_rx: mpsc::Receiver<TranscriptEvent>,
        llm_tx: mpsc::Sender<LlmEvent>,
        app_state: crate::app_state::AppStateRef,
    ) {
        self.running = true;
        log::info!("LLM 处理器已启动");

        while self.running {
            tokio::select! {
                Some(event) = stt_rx.recv() => {
                    match event {
                        TranscriptEvent::Final(text) if !text.is_empty() => {
                            log::info!("LLM 处理输入: {}", text);
                            app_state.set_processing(true);
                            
                            let ollama = self.ollama.clone();
                            let llm_tx = llm_tx.clone();
                            let app_state = app_state.clone();
                            let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
                            
                            tokio::spawn(async move {
                                match ollama.generate(&text, llm_tx, cancel_flag).await {
                                    Ok(_) => {
                                        log::debug!("LLM 生成完成");
                                    }
                                    Err(e) => {
                                        log::error!("LLM 生成错误: {}", e);
                                    }
                                }
                                app_state.set_processing(false);
                            });
                        }
                        TranscriptEvent::Partial(_) => {
                            log::debug!("收到部分转录，暂不处理");
                        }
                        _ => {}
                    }
                }
                else => break,
            }
        }

        log::info!("LLM 处理器已停止");
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

pub fn create_ollama(config: Option<OllamaConfig>) -> OllamaStream {
    let cfg = config.unwrap_or_default();
    OllamaStream::new(cfg)
}

pub async fn check_ollama_health(endpoint: &str) -> bool {
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    
    let health_endpoint = endpoint.replace("/api/generate", "/api/tags");
    
    match client.get(&health_endpoint).send().await {
        Ok(response) => response.status().is_success(),
        Err(_) => false,
    }
}

pub fn build_prompt(system_prompt: &str, user_input: &str) -> String {
    format!("### System:\n{}\n\n### User:\n{}\n\n### Assistant:\n", system_prompt, user_input)
}

/// 验证 Ollama 配置
pub fn validate_config(config: &OllamaConfig) -> Result<(), String> {
    if config.endpoint.is_empty() {
        return Err("Ollama 端点不能为空".to_string());
    }
    if config.model.is_empty() {
        return Err("模型名称不能为空".to_string());
    }
    if config.temperature < 0.0 || config.temperature > 1.0 {
        return Err("温度值必须在 0.0 到 1.0 之间".to_string());
    }
    if config.top_p < 0.0 || config.top_p > 1.0 {
        return Err("top_p 值必须在 0.0 到 1.0 之间".to_string());
    }
    if config.max_tokens < 1 {
        return Err("最大令牌数必须大于 0".to_string());
    }
    if config.timeout_ms < 1000 {
        return Err("超时时间必须大于 1000 毫秒".to_string());
    }
    Ok(())
}