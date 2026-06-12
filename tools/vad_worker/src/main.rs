use ndarray::{Array1, Array2, ArrayD, IxDyn};
use ort::{session::Session, value::Value};
use ort::session::builder::GraphOptimizationLevel;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::io::{self, Read, Write};

const SAMPLE_RATE: u32 = 16000;
const WINDOW_SIZE: usize = 512;
const CONTEXT_SIZE: usize = 64;

#[derive(Debug, Serialize)]
pub struct VadOutput {
    pub speech: bool,
    pub prob: f32,
}

#[derive(Debug, Serialize)]
pub struct VadReady {
    pub ready: bool,
}

#[derive(Debug, Deserialize)]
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

pub struct SileroVad {
    session: Session,
    config: VadConfig,
    state: Vec<f32>,
    sr: Vec<i64>,
    context: Vec<f32>,
    speech_start_samples: Option<usize>,
    silence_start_samples: Option<usize>,
    is_speaking: bool,
    total_samples: usize,
}

impl SileroVad {
    pub fn new(model_path: &Path, config: VadConfig) -> Result<Self, String> {
        eprintln!("加载 Silero VAD 模型: {:?}", model_path);
        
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

        // 按照官方demo初始化状态和上下文
        let state = vec![0.0f32; 2 * 1 * 128];
        let sr = vec![SAMPLE_RATE as i64];
        let context = vec![0.0; CONTEXT_SIZE];

        eprintln!("[VAD] 模型加载成功，采样率: {}Hz, 窗口大小: {} samples ({}ms)", 
            SAMPLE_RATE, WINDOW_SIZE, WINDOW_SIZE as f64 * 1000.0 / SAMPLE_RATE as f64);

        Ok(Self {
            session,
            config,
            state,
            sr,
            context,
            speech_start_samples: None,
            silence_start_samples: None,
            is_speaking: false,
            total_samples: 0,
        })
    }

    pub fn reset(&mut self) {
        self.state = vec![0.0f32; 2 * 1 * 128];
        self.context = vec![0.0; CONTEXT_SIZE];
        self.speech_start_samples = None;
        self.silence_start_samples = None;
        self.is_speaking = false;
        self.total_samples = 0;
    }

    pub fn calc_level(&mut self, audio_frame: &[f32]) -> Result<f32, String> {
        // 拼接上下文和输入
        let mut input_with_context = Vec::with_capacity(CONTEXT_SIZE + audio_frame.len());
        input_with_context.extend_from_slice(&self.context);
        input_with_context.extend_from_slice(audio_frame);

        // 使用(shape, data)元组方式创建Value
        let frame_value = Value::from_array(([1usize, input_with_context.len()], input_with_context))
            .map_err(|e| format!("创建输入值失败: {}", e))?;
        
        let state_value = Value::from_array(([2, 1, 128], self.state.clone()))
            .map_err(|e| format!("创建状态值失败: {}", e))?;
        
        let sr_value = Value::from_array(([1], self.sr.clone()))
            .map_err(|e| format!("创建采样率值失败: {}", e))?;

        // 运行模型推理
        let res = self.session.run([
            (&frame_value).into(),
            (&state_value).into(),
            (&sr_value).into(),
        ])
        .map_err(|e| format!("运行 VAD 推理失败: {}", e))?;

        // 提取并更新状态
        let (shape, state_data) = res["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("提取 stateN 失败: {}", e))?;
        self.state = state_data.to_vec();

        // 更新上下文：使用最后CONTEXT_SIZE个样本
        if audio_frame.len() >= CONTEXT_SIZE {
            self.context = audio_frame[audio_frame.len() - CONTEXT_SIZE..].to_vec();
        }

        // 提取语音概率
        let output = res["output"]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("提取 output 失败: {}", e))?;
        
        let prob = output.1[0];
        Ok(prob)
    }

    pub fn detect(&mut self, samples: &[f32]) -> Result<VadOutput, String> {
        let prob = self.calc_level(samples)?;
        let is_speech = prob > self.config.threshold;
        let samples_count = samples.len();
        
        self.total_samples += samples_count;

        let min_speech_samples = (self.config.min_speech_duration_ms as f64 * SAMPLE_RATE as f64 / 1000.0) as usize;
        let min_silence_samples = (self.config.min_silence_duration_ms as f64 * SAMPLE_RATE as f64 / 1000.0) as usize;

        if is_speech {
            if !self.is_speaking {
                if self.speech_start_samples.is_none() {
                    self.speech_start_samples = Some(self.total_samples);
                }

                let speech_duration_samples = self.total_samples - self.speech_start_samples.unwrap();
                if speech_duration_samples >= min_speech_samples {
                    self.is_speaking = true;
                    self.silence_start_samples = None;
                    eprintln!("[VAD] 检测到语音开始 (prob={:.2})", prob);
                }
            } else {
                self.silence_start_samples = None;
            }
        } else {
            if self.is_speaking {
                if self.silence_start_samples.is_none() {
                    self.silence_start_samples = Some(self.total_samples);
                }

                let silence_duration_samples = self.total_samples - self.silence_start_samples.unwrap();
                if silence_duration_samples >= min_silence_samples {
                    self.is_speaking = false;
                    self.speech_start_samples = None;
                    eprintln!("[VAD] 检测到语音结束");
                }
            } else {
                self.speech_start_samples = None;
            }
        }

        Ok(VadOutput {
            speech: self.is_speaking,
            prob,
        })
    }
}

fn default_vad_model_path() -> std::path::PathBuf {
    let mut path = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("."));
    path.pop(); // 移除可执行文件名
    path.pop(); // 移除 debug/release 目录
    path.pop(); // 移除 target 目录
    path.pop(); // 移除 vad_worker 目录
    path.pop(); // 移除 tools 目录
    path.push("models");
    path.push("silero_vad.onnx");
    path
}

fn main() {
    env_logger::init();
    
    let model_path = default_vad_model_path();
    let config = VadConfig::default();
    
    let mut vad = match SileroVad::new(&model_path, config) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("初始化 VAD 失败: {}", e);
            return;
        }
    };
    
    eprintln!("VAD Worker 已启动，等待音频输入...");
    
    let mut stdin = io::stdin();
    let mut stdout = io::stdout();
    
    let ready_signal = VadReady { ready: true };
    let ready_json = serde_json::to_string(&ready_signal).unwrap();
    writeln!(stdout, "{}", ready_json).unwrap();
    stdout.flush().unwrap();
    
    let mut buffer = vec![0u8; WINDOW_SIZE * 4];
    
    while let Ok(n) = stdin.read(&mut buffer) {
        if n == 0 {
            break;
        }
        
        let samples: Vec<f32> = buffer[..n]
            .chunks(4)
            .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect();
        
        if !samples.is_empty() {
            match vad.detect(&samples) {
                Ok(output) => {
                    let json = serde_json::to_string(&output).unwrap();
                    writeln!(stdout, "{}", json).unwrap();
                    stdout.flush().unwrap();
                }
                Err(e) => {
                    eprintln!("VAD 处理错误: {}", e);
                }
            }
        }
    }
    
    eprintln!("VAD Worker 已停止");
}
