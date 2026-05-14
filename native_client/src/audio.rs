use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::Arc;
use tokio::sync::mpsc;

pub struct AudioInput {
    _stream: cpal::Stream,
}

impl AudioInput {
    pub fn new(tx: mpsc::Sender<Vec<f32>>) -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| anyhow::anyhow!("No input device found"))?;

        // Get the default config as a fallback
        let default_config = device.default_input_config()?;
        
        // Try to find a 16kHz mono config, otherwise use default
        let supported_configs = device.supported_input_configs()?;
        let config = supported_configs
            .filter(|c| c.channels() == 1)
            .next()
            .map(|c| {
                // Try to force 16kHz if the range allows it
                let min = c.min_sample_rate().0;
                let max = c.max_sample_rate().0;
                if min <= 16000 && max >= 16000 {
                    c.with_sample_rate(cpal::SampleRate(16000))
                } else {
                    c.with_max_sample_rate()
                }
            })
            .unwrap_or(default_config)
            .config();

        println!("Audio device: {}", device.name()?);
        println!("Audio config: {:?}", config);

        let tx = Arc::new(tx);
        let stream = device.build_input_stream(
            &config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let _ = tx.blocking_send(data.to_vec());
            },
            |err| eprintln!("Audio stream error: {}", err),
            None,
        )?;

        stream.play()?;

        Ok(Self { _stream: stream })
    }
}
