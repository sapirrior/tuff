use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub struct SoundEngine {
    sink: Option<MixerDeviceSink>,
}

impl SoundEngine {
    pub fn new() -> Self {
        let sink = DeviceSinkBuilder::from_default_device()
            .and_then(|b| b.open_stream())
            .ok();
        Self { sink }
    }

    pub fn play_ogg(&self, path: &Path, volume: f32) {
        let Some(sink) = &self.sink else {
            return;
        };
        if volume <= 0.001 {
            return;
        }
        let Ok(file) = File::open(path) else {
            return;
        };
        let Ok(source) = Decoder::new_vorbis(BufReader::new(file)) else {
            return;
        };
        let player = Player::connect_new(sink.mixer());
        player.set_volume(volume.clamp(0.0, 1.5));
        player.append(source);
        player.detach();
    }
}
