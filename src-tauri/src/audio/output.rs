use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Stream, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

use super::ringbuffer::RingBufferRef;

pub struct AudioOutputConfig {
    pub sample_rate: u32,
    pub channels: u16,
    pub buffer_duration_ms: u32,
}

impl Default for AudioOutputConfig {
    fn default() -> Self {
        Self {
            sample_rate: 22050,
            channels: 1,
            buffer_duration_ms: 500,
        }
    }
}

pub struct AudioOutput {
    device: Device,
    config: StreamConfig,
    output_config: AudioOutputConfig,
    stream: Option<Stream>,
    ring_buffer: RingBufferRef,
    running: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
}

// 为 AudioOutput 实现 Send 特性，因为 cpal 的 Stream 不满足 Send
unsafe impl Send for AudioOutput {}

// 为 AudioOutput 实现 Sync 特性
unsafe impl Sync for AudioOutput {}

impl AudioOutput {
    pub fn new(config: AudioOutputConfig) -> Result<Self, String> {
        let host = cpal::default_host();
        
        let device = host
            .default_output_device()
            .ok_or_else(|| "未找到默认输出设备".to_string())?;
        
        let supported_config = device
            .default_output_config()
            .map_err(|e| format!("获取默认输出配置失败: {}", e))?;
        
        let mut stream_config: StreamConfig = supported_config.into();
        stream_config.channels = config.channels;
        stream_config.sample_rate.0 = config.sample_rate;
        
        let buffer_size = super::ringbuffer::calculate_buffer_size(
            config.sample_rate,
            config.channels,
            config.buffer_duration_ms,
        );
        let ring_buffer = Arc::new(super::ringbuffer::RingBuffer::new(buffer_size));
        
        log::info!(
            "音频输出设备: {}, 采样率: {}, 声道: {}",
            device.name().unwrap_or_else(|_| "Unknown".to_string()),
            stream_config.sample_rate.0,
            stream_config.channels
        );

        Ok(Self {
            device,
            config: stream_config,
            output_config: config,
            stream: None,
            ring_buffer,
            running: Arc::new(AtomicBool::new(false)),
            playing: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.running.load(Ordering::SeqCst) {
            return Err("音频输出已在运行".to_string());
        }

        self.running.store(true, Ordering::SeqCst);
        
        let ring_buffer = self.ring_buffer.clone();
        let running = self.running.clone();
        let playing = self.playing.clone();
        let _channels = self.output_config.channels as usize;
        
        let err_fn = |err| log::error!("音频输出流错误: {}", err);
        
        let stream = self
            .device
            .build_output_stream(
                &self.config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    if !running.load(Ordering::SeqCst) {
                        data.fill(0.0);
                        return;
                    }
                    
                    let mut bytes = vec![0u8; data.len() * 2];
                    let read_count = ring_buffer.read(&mut bytes);
                    
                    let samples_read = read_count / 2;
                    
                    for i in 0..data.len() {
                        if i < samples_read {
                            let byte_idx = i * 2;
                            let sample_i16 = i16::from_le_bytes([bytes[byte_idx], bytes[byte_idx + 1]]);
                            data[i] = sample_i16 as f32 / 32767.0;
                        } else {
                            data[i] = 0.0;
                        }
                    }
                    
                    if samples_read > 0 {
                        playing.store(true, Ordering::SeqCst);
                    } else {
                        playing.store(false, Ordering::SeqCst);
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| format!("创建输出流失败: {}", e))?;

        stream.play().map_err(|e| format!("启动输出流失败: {}", e))?;
        self.stream = Some(stream);
        
        log::info!("音频输出已启动");
        Ok(())
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.playing.store(false, Ordering::SeqCst);
        if let Some(stream) = self.stream.take() {
            drop(stream);
            log::info!("音频输出已停止");
        }
    }

    pub fn write_pcm(&self, data: &[f32]) -> usize {
        let bytes: Vec<u8> = data
            .iter()
            .flat_map(|&sample| {
                let sample_i16 = (sample * 32767.0).clamp(-32768.0, 32767.0) as i16;
                sample_i16.to_le_bytes()
            })
            .collect();
        self.ring_buffer.write(&bytes) / 2
    }

    pub fn write_bytes(&self, data: &[u8]) -> usize {
        self.ring_buffer.write(data)
    }

    pub fn write_i16_samples(&self, samples: &[i16]) -> usize {
        let bytes: Vec<u8> = samples.iter().flat_map(|&s| s.to_le_bytes()).collect();
        self.ring_buffer.write(&bytes) / 2
    }

    pub fn clear_buffer(&self) {
        self.ring_buffer.clear();
    }

    pub fn available_space(&self) -> usize {
        self.ring_buffer.available_write()
    }

    pub fn available_samples(&self) -> usize {
        self.ring_buffer.available_read() / 2
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    pub fn sample_rate(&self) -> u32 {
        self.output_config.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.output_config.channels
    }

    pub fn ring_buffer(&self) -> RingBufferRef {
        self.ring_buffer.clone()
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn list_output_devices() -> Result<Vec<String>, String> {
    let host = cpal::default_host();
    let devices: Vec<String> = host
        .output_devices()
        .map_err(|e| format!("获取输出设备列表失败: {}", e))?
        .filter_map(|d| d.name().ok())
        .collect();
    Ok(devices)
}

pub fn get_default_output_device_name() -> Option<String> {
    let host = cpal::default_host();
    host.default_output_device().and_then(|d| d.name().ok())
}

pub struct AudioOutputHandle {
    output: AudioOutput,
}

impl AudioOutputHandle {
    pub fn new(config: AudioOutputConfig) -> Result<Self, String> {
        let output = AudioOutput::new(config)?;
        Ok(Self { output })
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.output.start()
    }

    pub fn stop(&mut self) {
        self.output.stop();
    }

    pub fn write_pcm(&self, data: &[f32]) -> usize {
        self.output.write_pcm(data)
    }

    pub fn write_bytes(&self, data: &[u8]) -> usize {
        self.output.write_bytes(data)
    }

    pub fn write_i16_samples(&self, samples: &[i16]) -> usize {
        self.output.write_i16_samples(samples)
    }

    pub fn clear_buffer(&self) {
        self.output.clear_buffer();
    }

    pub fn is_running(&self) -> bool {
        self.output.is_running()
    }

    pub fn is_playing(&self) -> bool {
        self.output.is_playing()
    }

    pub fn sample_rate(&self) -> u32 {
        self.output.sample_rate()
    }

    pub fn channels(&self) -> u16 {
        self.output.channels()
    }
}

pub async fn play_audio_stream(
    mut rx: mpsc::Receiver<Vec<u8>>,
    output: Arc<AudioOutputHandle>,
    stop_flag: Arc<AtomicBool>,
) {
    while !stop_flag.load(Ordering::SeqCst) {
        match rx.recv().await {
            Some(audio_data) => {
                output.write_bytes(&audio_data);
            }
            None => break,
        }
    }
}

pub fn convert_sample_rate(input: &[i16], input_rate: u32, output_rate: u32) -> Vec<i16> {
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
        
        let sample = input[src_idx_floor] as f64 * (1.0 - frac) 
                   + input[src_idx_ceil] as f64 * frac;
        output.push(sample as i16);
    }
    
    output
}

pub fn bytes_to_i16_samples(bytes: &[u8]) -> Vec<i16> {
    bytes
        .chunks_exact(2)
        .map(|chunk| i16::from_le_bytes([chunk[0], chunk[1]]))
        .collect()
}

pub fn i16_samples_to_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|&s| s.to_le_bytes()).collect()
}
