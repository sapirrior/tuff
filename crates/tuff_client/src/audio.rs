use std::path::Path;

#[cfg(feature = "audio")]
pub struct SoundEngine {
    stream: Option<rodio::OutputStream>,
}

#[cfg(feature = "audio")]
impl SoundEngine {
    pub fn new() -> Self {
        let stream = rodio::OutputStreamBuilder::open_default_stream().ok();
        Self { stream }
    }

    pub fn play_ogg(&self, path: &Path, volume: f32) {
        let Some(stream) = &self.stream else {
            return;
        };
        let Ok(file) = std::fs::File::open(path) else {
            return;
        };
        let Ok(source) = rodio::Decoder::new_vorbis(std::io::BufReader::new(file)) else {
            return;
        };
        let sink = rodio::Sink::connect_new(stream.mixer());
        sink.set_volume(volume.clamp(0.0, 1.5));
        sink.append(source);
        sink.detach();
    }
}

#[cfg(not(feature = "audio"))]
pub struct SoundEngine;

#[cfg(not(feature = "audio"))]
impl SoundEngine {
    pub fn new() -> Self {
        Self
    }

    pub fn play_ogg(&self, _path: &Path, _volume: f32) {}
}
