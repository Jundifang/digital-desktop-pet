use std::collections::HashMap;
use std::sync::Arc;
use serde::Serialize;

use super::piper_worker::{PiperConfig, PiperWorkerRef};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct VoiceId {
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Voice {
    pub id: VoiceId,
    pub model_path: String,
    pub sample_rate: u32,
    pub speed: f32,
    pub speaker_id: i32,
    pub description: String,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            id: VoiceId { name: "model".to_string() },
            model_path: "voices/model.onnx".to_string(),
            sample_rate: 22050,
            speed: 1.0,
            speaker_id: 0,
            description: "默认语音".to_string(),
        }
    }
}

pub struct VoiceManager {
    voices: HashMap<VoiceId, Voice>,
    workers: HashMap<VoiceId, PiperWorkerRef>,
    active_voice: Option<VoiceId>,
}

impl VoiceManager {
    pub fn new() -> Self {
        Self {
            voices: HashMap::new(),
            workers: HashMap::new(),
            active_voice: None,
        }
    }

    pub fn add_voice(&mut self, voice: Voice) -> Result<(), String> {
        if self.voices.contains_key(&voice.id) {
            return Err(format!("语音 '{}' 已存在", voice.id.name));
        }

        let config = PiperConfig {
            model_path: voice.model_path.clone(),
            sample_rate: voice.sample_rate,
            speed: voice.speed,
            speaker_id: voice.speaker_id,
        };

        let worker = Arc::new(std::sync::Mutex::new(super::piper_worker::create_piper_worker(Some(config))));
        
        let voice_id_clone = voice.id.clone();
        let voice_name = voice_id_clone.name.clone();
        self.voices.insert(voice_id_clone.clone(), voice);
        self.workers.insert(voice_id_clone, worker);
        
        log::info!("添加语音: {}", voice_name);
        Ok(())
    }

    pub fn remove_voice(&mut self, voice_id: &VoiceId) -> Result<(), String> {
        if !self.voices.contains_key(voice_id) {
            return Err(format!("语音 '{}' 不存在", voice_id.name));
        }

        if let Some(worker) = self.workers.remove(voice_id) {
            let mut worker = worker.lock().unwrap();
            worker.stop();
        }
        
        self.voices.remove(voice_id);
        
        if self.active_voice.as_ref() == Some(voice_id) {
            self.active_voice = None;
        }
        
        log::info!("移除语音: {}", voice_id.name);
        Ok(())
    }

    pub fn get_voice(&self, voice_id: &VoiceId) -> Option<&Voice> {
        self.voices.get(voice_id)
    }

    pub fn list_voices(&self) -> Vec<Voice> {
        self.voices.values().cloned().collect()
    }

    pub fn set_active_voice(&mut self, voice_id: &VoiceId) -> Result<(), String> {
        if !self.voices.contains_key(voice_id) {
            return Err(format!("语音 '{}' 不存在", voice_id.name));
        }

        self.active_voice = Some(voice_id.clone());
        log::info!("设置活跃语音: {}", voice_id.name);
        Ok(())
    }

    pub fn get_active_voice(&self) -> Option<&Voice> {
        self.active_voice.as_ref().and_then(|id| self.voices.get(id))
    }

    pub fn get_active_worker(&self) -> Option<PiperWorkerRef> {
        self.active_voice.as_ref().and_then(|id| self.workers.get(id).cloned())
    }

    pub fn get_worker(&self, voice_id: &VoiceId) -> Option<PiperWorkerRef> {
        self.workers.get(voice_id).cloned()
    }

    pub fn start_all_workers(&mut self) -> Result<(), String> {
        for (voice_id, worker) in &self.workers {
            let mut worker = worker.lock().unwrap();
            if !worker.is_running() {
                if let Err(e) = worker.start() {
                    return Err(format!("启动语音 '{}' 的 worker 失败: {}", voice_id.name, e));
                }
            }
        }
        Ok(())
    }

    pub fn stop_all_workers(&mut self) {
        for (voice_id, worker) in &self.workers {
            let mut worker = worker.lock().unwrap();
            worker.stop();
            log::info!("停止语音 '{}' 的 worker", voice_id.name);
        }
    }

    pub fn update_voice_config(&mut self, voice_id: &VoiceId, config: PiperConfig) -> Result<(), String> {
        if !self.voices.contains_key(voice_id) {
            return Err(format!("语音 '{}' 不存在", voice_id.name));
        }

        if let Some(worker) = self.workers.get(voice_id) {
            let mut worker = worker.lock().unwrap();
            worker.stop();
            worker.set_model(config.model_path.clone());
            worker.set_speed(config.speed);
            worker.set_speaker_id(config.speaker_id);
            if let Err(e) = worker.start() {
                return Err(format!("重启 worker 失败: {}", e));
            }
        }

        if let Some(voice) = self.voices.get_mut(voice_id) {
            voice.model_path = config.model_path;
            voice.speed = config.speed;
            voice.speaker_id = config.speaker_id;
        }

        log::info!("更新语音 '{}' 的配置", voice_id.name);
        Ok(())
    }

    pub fn reload_voice(&mut self, voice_id: &VoiceId) -> Result<(), String> {
        if !self.voices.contains_key(voice_id) {
            return Err(format!("语音 '{}' 不存在", voice_id.name));
        }

        if let Some(worker) = self.workers.get(voice_id) {
            let mut worker = worker.lock().unwrap();
            if let Err(e) = worker.restart() {
                return Err(format!("重启 worker 失败: {}", e));
            }
        }

        log::info!("重新加载语音: {}", voice_id.name);
        Ok(())
    }
}

impl Default for VoiceManager {
    fn default() -> Self {
        let mut manager = Self::new();
        
        let default_voice = Voice {
            id: VoiceId { name: "default".to_string() },
            model_path: "voices/model.onnx".to_string(),
            sample_rate: 22050,
            speed: 1.0,
            speaker_id: 0,
            description: "默认语音".to_string(),
        };

        if let Err(e) = manager.add_voice(default_voice) {
            log::warn!("添加默认语音失败: {}", e);
        }

        if !manager.voices.is_empty() {
            let first_voice_id = manager.voices.keys().next().unwrap().clone();
            let _ = manager.set_active_voice(&first_voice_id);
        }

        manager
    }
}

pub type VoiceManagerRef = Arc<std::sync::Mutex<VoiceManager>>;

pub fn create_voice_manager() -> VoiceManager {
    VoiceManager::default()
}

pub fn detect_available_voices() -> Vec<Voice> {
    let mut voices = Vec::new();
    let voices_dir = std::path::Path::new("voices");

    if !voices_dir.exists() || !voices_dir.is_dir() {
        return voices;
    }

    let model_path = voices_dir.join("model.onnx");
    if model_path.exists() {
        voices.push(Voice {
            id: VoiceId { name: "default".to_string() },
            model_path: model_path.to_string_lossy().to_string(),
            sample_rate: 22050,
            speed: 1.0,
            speaker_id: 0,
            description: "默认语音".to_string(),
        });
    }

    voices
}

pub async fn validate_voice_model(model_path: &str) -> bool {
    match super::piper_worker::test_piper_connection(model_path).await {
        Ok(success) => success,
        Err(e) => {
            log::warn!("验证语音模型失败: {}", e);
            false
        }
    }
}
