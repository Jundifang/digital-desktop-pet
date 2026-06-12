use std::sync::Arc;

use tokio::sync::mpsc;

use crate::app_state::AppStateRef;
use crate::audio::AudioOutputHandle;
use crate::tts::PiperWorkerRef;

pub struct InterruptController {
    app_state: AppStateRef,
    piper_worker: Option<PiperWorkerRef>,
    running: bool,
}

impl InterruptController {
    pub fn new(app_state: AppStateRef) -> Self {
        Self {
            app_state,
            piper_worker: None,
            running: false,
        }
    }

    pub fn set_piper_worker(&mut self, worker: PiperWorkerRef) {
        self.piper_worker = Some(worker);
    }

    pub fn check_interrupt(&self) -> bool {
        self.app_state.is_interrupted()
    }

    pub fn trigger_interrupt(&self) {
        log::info!("触发中断");
        
        self.app_state.trigger_interrupt();
        
        self.reset_piper();
    }

    pub fn reset_interrupt(&self) {
        self.app_state.clear_interrupt();
    }

    pub fn reset_piper(&self) {
        if let Some(worker) = &self.piper_worker {
            let mut worker = worker.lock().unwrap();
            worker.stop();
            log::info!("Piper worker 已重置");
        }
    }

    pub async fn run(
        &mut self,
        mut vad_rx: mpsc::Receiver<crate::app_state::VadEvent>,
    ) {
        self.running = true;
        log::info!("中断控制器已启动");

        while self.running {
            tokio::select! {
                Some(event) = vad_rx.recv() => {
                    match event {
                        crate::app_state::VadEvent::SpeechStart => {
                            if self.app_state.is_speaking() {
                                log::info!("检测到用户说话，中断 AI 语音");
                                self.trigger_interrupt();
                            }
                        }
                        _ => {}
                    }
                }
                else => break,
            }
        }

        log::info!("中断控制器已停止");
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

pub type InterruptControllerRef = Arc<InterruptController>;

pub fn create_interrupt_controller(app_state: AppStateRef) -> InterruptController {
    InterruptController::new(app_state)
}

pub async fn handle_interrupt(
    controller: InterruptControllerRef,
    vad_event: crate::app_state::VadEvent,
) {
    match vad_event {
        crate::app_state::VadEvent::SpeechStart => {
            if controller.app_state.is_speaking() {
                controller.trigger_interrupt();
            }
        }
        _ => {}
    }
}

pub fn check_and_handle_interrupt(
    app_state: AppStateRef,
    audio_output: Option<Arc<AudioOutputHandle>>,
    piper_worker: Option<PiperWorkerRef>,
) {
    if app_state.is_interrupted() {
        log::info!("处理中断");
        
        if let Some(output) = audio_output {
            output.clear_buffer();
        }
        
        if let Some(worker) = piper_worker {
            let mut worker = worker.lock().unwrap();
            worker.stop();
        }
        
        app_state.clear_interrupt();
    }
}

pub fn setup_interrupt_handler(
    app_state: AppStateRef,
    vad_rx: mpsc::Receiver<crate::app_state::VadEvent>,
    _audio_output: Arc<AudioOutputHandle>,
    piper_worker: PiperWorkerRef,
) {
    let mut controller = InterruptController::new(app_state);
    controller.set_piper_worker(piper_worker);
    
    tokio::spawn(async move {
        controller.run(vad_rx).await;
    });
}

pub fn interrupt_pipeline(
    app_state: AppStateRef,
    audio_output: &AudioOutputHandle,
    piper_worker: &PiperWorkerRef,
) {
    log::info!("中断整个 pipeline");
    
    app_state.trigger_interrupt();
    
    audio_output.clear_buffer();
    
    let mut worker = piper_worker.lock().unwrap();
    worker.stop();
}

pub fn reset_pipeline(
    app_state: AppStateRef,
    audio_output: &AudioOutputHandle,
    piper_worker: &PiperWorkerRef,
) {
    log::info!("重置 pipeline");
    
    app_state.clear_interrupt();
    app_state.set_speaking(false);
    app_state.set_processing(false);
    app_state.set_listening(true);
    
    audio_output.clear_buffer();
    
    let mut worker = piper_worker.lock().unwrap();
    if !worker.is_running() {
        let _ = worker.start();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interrupt_trigger() {
        let app_state = Arc::new(crate::app_state::AppState::new());
        let controller = InterruptController::new(app_state.clone());
        
        app_state.set_speaking(true);
        app_state.set_processing(true);
        
        controller.trigger_interrupt();
        
        assert!(!app_state.is_speaking());
        assert!(!app_state.is_processing());
        assert!(app_state.is_interrupted());
    }

    #[test]
    fn test_interrupt_reset() {
        let app_state = Arc::new(crate::app_state::AppState::new());
        let controller = InterruptController::new(app_state.clone());
        
        app_state.set_interrupt(true);
        
        controller.reset_interrupt();
        
        assert!(!app_state.is_interrupted());
    }
}
