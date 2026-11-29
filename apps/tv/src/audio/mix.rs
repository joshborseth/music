//! A song as the engine decodes it: the song itself, or for karaoke its
//! instrumental with the vocals mixed back in at the guide level.
//!
//! The server encodes a karaoke track's two parts from the same samples
//! with the same encoder, so their packets line up frame for frame: each
//! is decoded into its own buffer, and as much as both hold is mixed out.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use super::decode::{CHANNELS, TrackDecoder};

/// The guide vocal's level, 0 (none) to 1 (as sung), shared with the engine
/// so a change is heard within a packet.
#[derive(Debug, Clone)]
pub struct GuideLevel(Arc<AtomicU32>);

impl Default for GuideLevel {
    fn default() -> Self {
        Self(Arc::new(AtomicU32::new(DEFAULT_GUIDE.to_bits())))
    }
}

/// A trace of the singer to sing along with, quiet enough to hide behind.
pub const DEFAULT_GUIDE: f32 = 0.0;

impl GuideLevel {
    pub fn set(&self, level: f32) {
        self.0
            .store(level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// How far the guide level moves per sample frame when it changes: about
/// 50 ms from silent to full, so a change never clicks.
const GUIDE_STEP: f32 = 1.0 / 2205.0;
/// Decode ahead until both parts hold this many samples, or one has ended.
const BUFFERED: usize = 2048 * CHANNELS;

pub struct KaraokeDecoder {
    instrumental: TrackDecoder,
    vocals: Option<TrackDecoder>,
    instrumental_samples: Vec<f32>,
    vocal_samples: Vec<f32>,
    instrumental_ended: bool,
    guide: GuideLevel,
    level: f32,
}

impl KaraokeDecoder {
    pub fn new(instrumental: TrackDecoder, vocals: TrackDecoder, guide: GuideLevel) -> Self {
        let level = guide.get();
        // Parts at different rates can't be mixed sample for sample.
        let vocals = (vocals.rate == instrumental.rate).then_some(vocals);
        Self {
            instrumental,
            vocals,
            instrumental_samples: Vec::new(),
            vocal_samples: Vec::new(),
            instrumental_ended: false,
            guide,
            level,
        }
    }

    pub fn rate(&self) -> u32 {
        self.instrumental.rate
    }

    pub fn decode_into(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        while !self.instrumental_ended && self.instrumental_samples.len() < BUFFERED {
            self.instrumental_ended = !self
                .instrumental
                .decode_into(&mut self.instrumental_samples)?;
        }
        while let Some(vocals) = self.vocals.as_mut()
            && self.vocal_samples.len() < self.instrumental_samples.len()
        {
            match vocals.decode_into(&mut self.vocal_samples) {
                Ok(true) => {}
                Ok(false) => self.vocals = None,
                // The guide is a nicety: the song goes on without it.
                Err(message) => {
                    log::warn!("the guide vocal broke off: {message}");
                    self.vocals = None;
                }
            }
        }
        let count = self.instrumental_samples.len();
        if count == 0 {
            return Ok(false);
        }
        let target = self.guide.get();
        out.reserve(count);
        for (index, frame) in self.instrumental_samples.chunks_exact(CHANNELS).enumerate() {
            if self.level < target {
                self.level = (self.level + GUIDE_STEP).min(target);
            } else if self.level > target {
                self.level = (self.level - GUIDE_STEP).max(target);
            }
            for (channel, sample) in frame.iter().enumerate() {
                let vocal = self
                    .vocal_samples
                    .get(index * CHANNELS + channel)
                    .copied()
                    .unwrap_or(0.0);
                out.push(sample + self.level * vocal);
            }
        }
        self.instrumental_samples.clear();
        let used = count.min(self.vocal_samples.len());
        self.vocal_samples.drain(..used);
        Ok(true)
    }
}

/// What the engine decodes a song with.
pub enum SongDecoder {
    Plain(TrackDecoder),
    Karaoke(Box<KaraokeDecoder>),
}

impl SongDecoder {
    pub fn rate(&self) -> u32 {
        match self {
            Self::Plain(decoder) => decoder.rate,
            Self::Karaoke(decoder) => decoder.rate(),
        }
    }

    /// Decode the next stretch and append its samples to `out`; `Ok(false)` at the end.
    pub fn decode_into(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        match self {
            Self::Plain(decoder) => decoder.decode_into(out),
            Self::Karaoke(decoder) => decoder.decode_into(out),
        }
    }
}
