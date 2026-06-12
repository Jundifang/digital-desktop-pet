use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;
use serde::{Deserialize, Serialize};
use ort::{session::Session, value::Value};
use ort::session::builder::GraphOptimizationLevel;

const SAMPLE_RATE: u32 = 16000;
const WINDOW_SIZE: usize = 512;
const CONTEXT_SIZE: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VadOutput {
    pub speech: bool,
    pub prob: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
            window_size_samples: WINDOW_SIZE,
        }
    }
}

pub struct VadInference {
    session: Session,
    config: VadConfig,
    state: Vec<f32>,
    sr: i64,
    context: Vec<f32>,
    speech_start_time: Option<std::time::Instant>,
    silence_start_time: Option<std::time::Instant>,
    is_speaking: bool,
}

impl VadInference {
    pub fn new(model_path: &Path, config: VadConfig) -> Result<Self, String> {
        log::info!("加载 Silero VAD 模型: {:?}", model_path);

        if !model_path.exists() {
            return Err(format!(
                "VAD 模型文件不存在: {:?}\n请确保 silero_vad.onnx 文件位于 models/ 目录下",
                model_path
            ));
        }

        let session = Session::builder()
            .map_err(|e: ort::Error| {
                if e.to_string().contains("onnxruntime") || e.to_string().contains("dll") {
                    format!(
                        "加载 ONNX Runtime 失败: {}\n\n请确保已安装 ONNX Runtime:\n\
                         1. 从 https://github.com/microsoft/onnxruntime/releases 下载 onnxruntime-win-x64\n\
                         2. 将 onnxruntime.dll 复制到程序目录\n\
                         3. 或将 onnxruntime.dll 所在目录添加到系统 PATH",
                        e
                    )
                } else {
                    format!("创建 ONNX Session 失败: {}", e)
                }
            })?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| format!("设置优化级别失败: {}", e))?
            .commit_from_file(model_path)
            .map_err(|e| format!("加载 VAD 模型失败: {}", e))?;

        let state = vec![0.0f32; 2 * 1 * 128];
        let sr = SAMPLE_RATE as i64;
        let context = vec![0.0; CONTEXT_SIZE];

        log::info!("[VAD] 模型加载成功，采样率: {}Hz, 窗口大小: {} samples ({}ms)",
            SAMPLE_RATE, WINDOW_SIZE, WINDOW_SIZE as f64 * 1000.0 / SAMPLE_RATE as f64);

        Ok(Self {
            session,
            config,
            state,
            sr,
            context,
            speech_start_time: None,
            silence_start_time: None,
            is_speaking: false,
        })
    }

    pub fn reset(&mut self) {
        self.state = vec![0.0f32; 2 * 1 * 128];
        self.context = vec![0.0; CONTEXT_SIZE];
        self.speech_start_time = None;
        self.silence_start_time = None;
        self.is_speaking = false;
    }

    fn calc_prob(&mut self, audio_frame: &[f32]) -> Result<f32, String> {
        let mut input_with_context = Vec::with_capacity(CONTEXT_SIZE + audio_frame.len());
        input_with_context.extend_from_slice(&self.context);
        input_with_context.extend_from_slice(audio_frame);

        let frame_value = Value::from_array(([1usize, input_with_context.len()], input_with_context))
            .map_err(|e| format!("创建输入值失败: {}", e))?;

        let state_value = Value::from_array(([2, 1, 128], self.state.clone()))
            .map_err(|e| format!("创建状态值失败: {}", e))?;

        let sr_value = Value::from_array(([1], vec![self.sr]))
            .map_err(|e| format!("创建采样率值失败: {}", e))?;

        let res = self.session.run([
            (&frame_value).into(),
            (&state_value).into(),
            (&sr_value).into(),
        ])
        .map_err(|e| format!("运行 VAD 推理失败: {}", e))?;

        let state_out = res["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("提取 stateN 失败: {}", e))?;
        let (_shape, state_data) = state_out;
        self.state = state_data.to_vec();

        if audio_frame.len() >= CONTEXT_SIZE {
            self.context = audio_frame[audio_frame.len() - CONTEXT_SIZE..].to_vec();
        }

        let output = res["output"]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("提取 output 失败: {}", e))?;
        let (_shape, output_data) = output;

        let prob = output_data[0];
        Ok(prob)
    }

    pub fn detect(&mut self, samples: &[f32]) -> Result<VadOutput, String> {
        let prob = self.calc_prob(samples)?;
        let is_speech = prob > self.config.threshold;
        let now = std::time::Instant::now();

        if is_speech {
            if !self.is_speaking {
                if self.speech_start_time.is_none() {
                    self.speech_start_time = Some(now);
                }

                let speech_duration = now.duration_since(self.speech_start_time.unwrap()).as_millis() as u32;
                if speech_duration >= self.config.min_speech_duration_ms {
                    self.is_speaking = true;
                    self.silence_start_time = None;
                    log::info!("[VAD] 检测到语音开始 (prob={:.2})", prob);
                }
            } else {
                self.silence_start_time = None;
            }
        } else {
            if self.is_speaking {
                if self.silence_start_time.is_none() {
                    self.silence_start_time = Some(now);
                }

                let silence_duration = now.duration_since(self.silence_start_time.unwrap()).as_millis() as u32;
                if silence_duration >= self.config.min_silence_duration_ms {
                    self.is_speaking = false;
                    self.speech_start_time = None;
                    log::info!("[VAD] 检测到语音结束");
                }
            } else {
                self.speech_start_time = None;
            }
        }

        Ok(VadOutput {
            speech: self.is_speaking,
            prob,
        })
    }

    pub fn config(&self) -> &VadConfig {
        &self.config
    }
}

pub type VadRef = Arc<Mutex<VadInference>>;

pub async fn create_vad(
    _model_path: Option<&str>,
    _config_path: Option<&str>,
) -> Result<VadRef, String> {
    let config = VadConfig::default();

    let mut project_root = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    project_root.pop();
    project_root.pop();
    project_root.pop();
    project_root.pop();

    let mut model_path = project_root.clone();
    model_path.push("models");
    model_path.push("silero_vad.onnx");

    log::info!("[VAD] 初始化 VAD 推理，模型路径: {:?}", model_path);

    let vad = VadInference::new(&model_path, config)
        .map_err(|e| format!("创建 VAD 推理失败: {}", e))?;

    Ok(Arc::new(tokio::sync::Mutex::new(vad)))
}
