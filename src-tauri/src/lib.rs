use std::sync::Arc;
use tauri::Manager;
mod commands;
mod app_state;
mod audio;
mod vad;
mod stt;
mod llm;
mod tts;
mod pipeline;
mod control;
mod selection_hook;

pub use app_state::*;
pub use audio::*;
pub use vad::*;
pub use stt::*;
pub use llm::*;
pub use tts::*;
pub use pipeline::*;
pub use control::*;
pub use selection_hook::*;

static STT_COORDINATOR: once_cell::sync::Lazy<Arc<tokio::sync::Mutex<Option<stt::SttCoordinator>>>> =
    once_cell::sync::Lazy::new(|| Arc::new(tokio::sync::Mutex::new(None)));

pub fn run() {
    #[cfg(not(debug_assertions))]
    {
        use std::panic;
        panic::set_hook(Box::new(|_| {
            std::process::exit(1);
        }));
    }

    // 初始化日志系统
    env_logger::Builder::from_default_env()
        .filter_level(log::LevelFilter::Debug)
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_system_info,
            commands::get_performance_metrics,
            commands::toggle_mode,
            commands::init_voice_pipeline,
            commands::start_voice_pipeline,
            commands::stop_voice_pipeline,
            commands::switch_voice,
            commands::list_voices,
            commands::test_voice_pipeline,
            commands::get_pipeline_status,
            commands::process_audio_chunk,
            commands::send_chat_message,
            commands::send_chat_message_sync,
            commands::tts_synthesize,
            commands::start_stt_pipeline,
            commands::stop_stt_pipeline,
            commands::start_selection_hook,
            commands::stop_selection_hook,
            commands::is_selection_hook_running,
            commands::clear_toolbar_visible,
        ])
        .setup(|app| {
            log::info!("应用程序设置初始化");

            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_always_on_top(true);
                let _ = window.set_decorations(false);
                let _ = window.set_skip_taskbar(true);
                log::info!("窗口配置完成");

                // 监听窗口关闭事件，确保资源释放
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { .. } = event {
                        log::info!("主窗口关闭请求，开始清理资源");
                        
                        // 停止选择钩子
                        if crate::selection_hook::is_hook_running() {
                            if let Err(e) = crate::selection_hook::stop_selection_hook() {
                                log::error!("停止选择钩子失败: {}", e);
                            } else {
                                log::info!("选择钩子已停止");
                            }
                        }
                        
                        log::info!("资源清理完成");
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("启动桌面智能桌宠时发生错误");
}
