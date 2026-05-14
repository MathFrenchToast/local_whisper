use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};

pub async fn start_websocket(
    url: String,
    mut audio_rx: mpsc::Receiver<Vec<f32>>,
    text_tx: mpsc::Sender<String>,
    is_active: Arc<Mutex<bool>>,
) -> Result<()> {
    let (ws_stream, _) = connect_async(&url).await?;
    let (mut write, mut read) = ws_stream.split();

    let is_active_send = Arc::clone(&is_active);
    let send_task = tokio::spawn(async move {
        while let Some(audio) = audio_rx.recv().await {
            if *is_active_send.lock().await {
                // Convert f32 to i16 for the server
                let i16_audio: Vec<i16> = audio
                    .iter()
                    .map(|&sample| (sample * i16::MAX as f32) as i16)
                    .collect();
                
                let bytes: Vec<u8> = i16_audio.iter().flat_map(|&s| s.to_le_bytes()).collect();
                if let Err(e) = write.send(Message::Binary(bytes.into())).await {
                    eprintln!("WS Send error: {}", e);
                    break;
                }
            }
        }
    });

    let receive_task = tokio::spawn(async move {
        while let Some(msg) = read.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    let _ = text_tx.send(text.to_string()).await;
                }
                Ok(_) => {}
                Err(e) => {
                    eprintln!("WS Receive error: {}", e);
                    break;
                }
            }
        }
    });

    let _ = tokio::join!(send_task, receive_task);
    Ok(())
}
