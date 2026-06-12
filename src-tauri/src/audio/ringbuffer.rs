use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

pub struct RingBuffer {
    buffer: Vec<u8>,
    capacity: usize,
    write_pos: AtomicUsize,
    read_pos: AtomicUsize,
}

impl RingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            buffer: vec![0u8; capacity],
            capacity,
            write_pos: AtomicUsize::new(0),
            read_pos: AtomicUsize::new(0),
        }
    }

    pub fn write(&self, data: &[u8]) -> usize {
        let write_pos = self.write_pos.load(Ordering::Relaxed);
        let read_pos = self.read_pos.load(Ordering::Relaxed);
        
        let available = if write_pos >= read_pos {
            self.capacity - (write_pos - read_pos)
        } else {
            read_pos - write_pos
        };
        
        let to_write = data.len().min(available - 1);
        if to_write == 0 {
            return 0;
        }

        let buffer = self.buffer.as_slice();
        let buffer_ptr = buffer.as_ptr() as *mut u8;
        
        for (i, &byte) in data.iter().take(to_write).enumerate() {
            let pos = (write_pos + i) % self.capacity;
            unsafe {
                *buffer_ptr.add(pos) = byte;
            }
        }

        self.write_pos.store((write_pos + to_write) % self.capacity, Ordering::Release);
        to_write
    }

    pub fn read(&self, output: &mut [u8]) -> usize {
        let read_pos = self.read_pos.load(Ordering::Relaxed);
        let write_pos = self.write_pos.load(Ordering::Acquire);
        
        let available = if write_pos >= read_pos {
            write_pos - read_pos
        } else {
            self.capacity - read_pos + write_pos
        };
        
        let to_read = output.len().min(available);
        if to_read == 0 {
            return 0;
        }

        let buffer = self.buffer.as_slice();
        
        for i in 0..to_read {
            let pos = (read_pos + i) % self.capacity;
            output[i] = buffer[pos];
        }

        self.read_pos.store((read_pos + to_read) % self.capacity, Ordering::Release);
        to_read
    }

    pub fn available_read(&self) -> usize {
        let read_pos = self.read_pos.load(Ordering::Relaxed);
        let write_pos = self.write_pos.load(Ordering::Relaxed);
        
        if write_pos >= read_pos {
            write_pos - read_pos
        } else {
            self.capacity - read_pos + write_pos
        }
    }

    pub fn available_write(&self) -> usize {
        let read_pos = self.read_pos.load(Ordering::Relaxed);
        let write_pos = self.write_pos.load(Ordering::Relaxed);
        
        if write_pos >= read_pos {
            self.capacity - (write_pos - read_pos) - 1
        } else {
            read_pos - write_pos - 1
        }
    }

    pub fn clear(&self) {
        self.write_pos.store(0, Ordering::SeqCst);
        self.read_pos.store(0, Ordering::SeqCst);
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn is_empty(&self) -> bool {
        self.available_read() == 0
    }

    pub fn is_full(&self) -> bool {
        self.available_write() == 0
    }
}

pub type RingBufferRef = Arc<RingBuffer>;

pub struct AudioRingBuffer {
    inner: RingBufferRef,
    sample_rate: u32,
    channels: u16,
}

impl AudioRingBuffer {
    pub fn new(capacity: usize, sample_rate: u32, channels: u16) -> Self {
        Self {
            inner: Arc::new(RingBuffer::new(capacity)),
            sample_rate,
            channels,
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
        self.inner.write(&bytes) / 2
    }

    pub fn read_pcm(&self, output: &mut [f32]) -> usize {
        let mut bytes = vec![0u8; output.len() * 2];
        let read_count = self.inner.read(&mut bytes) / 2;
        
        for i in 0..read_count {
            let byte_idx = i * 2;
            if byte_idx + 1 < bytes.len() {
                let sample_i16 = i16::from_le_bytes([bytes[byte_idx], bytes[byte_idx + 1]]);
                output[i] = sample_i16 as f32 / 32767.0;
            }
        }
        read_count
    }

    pub fn write_bytes(&self, data: &[u8]) -> usize {
        self.inner.write(data)
    }

    pub fn read_bytes(&self, output: &mut [u8]) -> usize {
        self.inner.read(output)
    }

    pub fn available_samples(&self) -> usize {
        self.inner.available_read() / 2
    }

    pub fn available_bytes(&self) -> usize {
        self.inner.available_read()
    }

    pub fn clear(&self) {
        self.inner.clear();
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn inner(&self) -> RingBufferRef {
        self.inner.clone()
    }
}

pub fn calculate_buffer_size(sample_rate: u32, channels: u16, duration_ms: u32) -> usize {
    let samples = (sample_rate as u64 * duration_ms as u64 / 1000) as usize;
    samples * channels as usize * 2
}

pub fn create_audio_buffer(sample_rate: u32, channels: u16, buffer_duration_ms: u32) -> AudioRingBuffer {
    let capacity = calculate_buffer_size(sample_rate, channels, buffer_duration_ms);
    AudioRingBuffer::new(capacity, sample_rate, channels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ring_buffer_basic() {
        let rb = RingBuffer::new(1024);
        
        let data = [1u8, 2, 3, 4, 5];
        assert_eq!(rb.write(&data), 5);
        
        let mut output = [0u8; 5];
        assert_eq!(rb.read(&mut output), 5);
        assert_eq!(output, data);
    }

    #[test]
    fn test_ring_buffer_wrap_around() {
        let rb = RingBuffer::new(8);
        
        let data1 = [1u8, 2, 3, 4, 5];
        assert_eq!(rb.write(&data1), 5);
        
        let mut output = [0u8; 3];
        assert_eq!(rb.read(&mut output), 3);
        assert_eq!(output, [1, 2, 3]);
        
        let data2 = [6u8, 7, 8];
        assert_eq!(rb.write(&data2), 3);
        
        let mut output2 = [0u8; 5];
        assert_eq!(rb.read(&mut output2), 5);
        assert_eq!(output2, [4, 5, 6, 7, 8]);
    }

    #[test]
    fn test_audio_ring_buffer() {
        let arb = AudioRingBuffer::new(1024, 16000, 1);
        
        let samples = [0.5f32, 0.25, -0.5, -0.25];
        assert_eq!(arb.write_pcm(&samples), 4);
        
        let mut output = [0.0f32; 4];
        assert_eq!(arb.read_pcm(&mut output), 4);
        
        for (i, &expected) in samples.iter().enumerate() {
            assert!((output[i] - expected).abs() < 0.001);
        }
    }
}
