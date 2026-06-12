use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Stream, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::app_state::AudioFrame;

pub struct AudioInputConfig {
    pub sample_rate: u32,
    pub channels: u16,
    pub buffer_size: u32,
}

impl Default for AudioInputConfig {
    fn default() -> Self {
        Self {
            sample_rate: 16000,
            channels: 1,
            buffer_size: 512,
        }
    }
}

pub struct AudioInput {
    device: Device,
    config: StreamConfig,
    input_config: AudioInputConfig,
    stream: Option<Stream>,
    running: Arc<AtomicBool>,
}

// 为 AudioInput 实现 Send 特性，因为 cpal 的 Stream 不满足 Send
unsafe impl Send for AudioInput {}

// 为 AudioInput 实现 Sync 特性
unsafe impl Sync for AudioInput {}

impl AudioInput {
    pub fn new(config: AudioInputConfig) -> Result<Self, String> {
        let host = cpal::default_host();
        
        let device = host
            .default_input_device()
            .ok_or_else(|| "未找到默认输入设备".to_string())?;
        
        let supported_config = device
            .default_input_config()
            .map_err(|e| format!("获取默认输入配置失败: {}", e))?;
        
        let _sample_format = supported_config.sample_format();
        let mut stream_config: StreamConfig = supported_config.into();
        stream_config.channels = config.channels;
        stream_config.sample_rate.0 = config.sample_rate;
        
        log::info!(
            "音频输入设备: {}, 采样率: {}, 声道: {}",
            device.name().unwrap_or_else(|_| "Unknown".to_string()),
            stream_config.sample_rate.0,
            stream_config.channels
        );

        Ok(Self {
            device,
            config: stream_config,
            input_config: config,
            stream: None,
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn start(&mut self, audio_tx: mpsc::Sender<AudioFrame>) -> Result<(), String> {
        if self.running.load(Ordering::SeqCst) {
            return Err("音频输入已在运行".to_string());
        }

        let running = self.running.clone();
        let sample_rate = self.input_config.sample_rate;
        let channels = self.input_config.channels;
        
        running.store(true, Ordering::SeqCst);

        let err_fn = |err| log::error!("音频输入流错误: {}", err);
        
        let stream = self
            .device
            .build_input_stream(
                &self.config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    if !running.load(Ordering::SeqCst) {
                        return;
                    }
                    
                    let samples = data.to_vec();
                    let frame = AudioFrame {
                        samples,
                        sample_rate,
                        channels,
                    };
                    
                    let _ = audio_tx.blocking_send(frame);
                },
                err_fn,
                None,
            )
            .map_err(|e| format!("创建输入流失败: {}", e))?;

        stream.play().map_err(|e| format!("启动输入流失败: {}", e))?;
        self.stream = Some(stream);
        
        log::info!("音频输入已启动");
        Ok(())
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(stream) = self.stream.take() {
            drop(stream);
            log::info!("音频输入已停止");
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn sample_rate(&self) -> u32 {
        self.input_config.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.input_config.channels
    }
}

impl Drop for AudioInput {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn list_input_devices() -> Result<Vec<String>, String> {
    let host = cpal::default_host();
    let devices: Vec<String> = host
        .input_devices()
        .map_err(|e| format!("获取输入设备列表失败: {}", e))?
        .filter_map(|d| d.name().ok())
        .collect();
    Ok(devices)
}

pub fn get_default_input_device_name() -> Option<String> {
    let host = cpal::default_host();
    host.default_input_device().and_then(|d| d.name().ok())
}

pub struct AudioInputHandle {
    input: AudioInput,
    running: Arc<AtomicBool>,
}

impl AudioInputHandle {
    pub fn new(config: AudioInputConfig) -> Result<Self, String> {
        let input = AudioInput::new(config)?;
        let running = input.running.clone();
        Ok(Self { input, running })
    }

    pub fn start(&mut self, audio_tx: mpsc::Sender<AudioFrame>) -> Result<(), String> {
        self.input.start(audio_tx)
    }

    pub fn stop(&mut self) {
        self.input.stop();
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn sample_rate(&self) -> u32 {
        self.input.sample_rate()
    }

    pub fn channels(&self) -> u16 {
        self.input.channels()
    }
}

pub fn resample_audio(input: &[f32], input_rate: u32, output_rate: u32) -> Vec<f32> {
    if input_rate == output_rate {
        return input.to_vec();
    }
    
    let ratio = output_rate as f64 / input_rate as f64;
    let output_len = (input.len() as f64 * ratio) as usize;
    let mut output = Vec::with_capacity(output_len);
    
    for i in 0..output_len {
        let src_idx = i as f64 / ratio;
        let src_idx_floor = src_idx.floor() as usize;
        let src_idx_ceil = (src_idx_floor + 1).min(input.len() - 1);
        let frac = src_idx - src_idx_floor as f64;
        
        let sample = input[src_idx_floor] * (1.0 - frac) as f32 + input[src_idx_ceil] * frac as f32;
        output.push(sample);
    }
    
    output
}

pub fn convert_to_mono(stereo: &[f32]) -> Vec<f32> {
    stereo
        .chunks(2)
        .map(|chunk| {
            if chunk.len() == 2 {
                (chunk[0] + chunk[1]) / 2.0
            } else {
                chunk[0]
            }
        })
        .collect()
}

pub fn normalize_audio(samples: &[f32]) -> Vec<f32> {
    if samples.is_empty() {
        return samples.to_vec();
    }
    
    let max_abs = samples
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, |a, b| a.max(b));
    
    if max_abs < 0.001 {
        return samples.to_vec();
    }
    
    samples.iter().map(|s| s / max_abs).collect()
}
