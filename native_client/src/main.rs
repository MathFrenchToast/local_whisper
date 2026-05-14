mod audio;
mod tray;
mod websocket;

use anyhow::Result;
use enigo::{Enigo, Keyboard, Settings};
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

fn main() -> Result<()> {
    // On Linux, GTK must be initialized on the main thread before any UI work.
    #[cfg(target_os = "linux")]
    {
        gtk::init()?;
    }

    // Start the tokio runtime
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        run_app().await
    })
}

async fn run_app() -> Result<()> {
    let (audio_tx, audio_rx) = mpsc::channel(100);
    let (text_tx, mut text_rx) = mpsc::channel(100);
    let (toggle_tx, mut toggle_rx) = mpsc::channel(10);
    
    let is_active = Arc::new(Mutex::new(false));
    
    // Initialize Enigo for typing
    let mut enigo = Enigo::new(&Settings::default())?;
    
    // Initialize Tray and Hotkeys
    let mut tray_manager = tray::TrayManager::new(Arc::clone(&is_active), toggle_tx)?;
    
    // Start Audio Input
    let _audio_input = audio::AudioInput::new(audio_tx)?;
    
    // Start WebSocket
    let websocket_url = "ws://127.0.0.1:8000/ws/asr".to_string();
    let is_active_ws = Arc::clone(&is_active);
    tokio::spawn(async move {
        if let Err(e) = websocket::start_websocket(websocket_url, audio_rx, text_tx, is_active_ws).await {
            eprintln!("WebSocket task failed: {}", e);
        }
    });
    
    println!("Native Client Started. Press F8 to toggle.");
    
    // Main Orchestration Loop
    loop {
        // On Linux, we need to let GTK process its events.
        #[cfg(target_os = "linux")]
        {
            while gtk::events_pending() {
                gtk::main_iteration();
            }
        }

        tokio::select! {
            res = toggle_rx.recv() => {
                if res.is_some() {
                    let mut active = is_active.lock().await;
                    *active = !*active;
                    println!("Typing state: {}", if *active { "Active" } else { "Inactive" });
                    let _ = tray_manager.update_state(*active);
                }
            }
            res = text_rx.recv() => {
                if let Some(text) = res {
                    println!("Received: {}", text);
                    if let Err(e) = enigo.text(&format!("{} ", text.trim())) {
                        eprintln!("Typing error: {}", e);
                    }
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(50)) => {
                // Periodically yield to allow the GTK loop to run
            }
        }
    }
}
