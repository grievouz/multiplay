//! Every video's sound ends up here, in one mix that is entirely ours.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, RingBuffer};

pub const CHANNELS: usize = 2;
/// What every video is brought to before its own volume applies.
pub const TARGET_LUFS: f32 = -20.0;
/// Quiet videos are raised by this much at most, or their noise takes over.
const MAX_BOOST_DB: f32 = 12.0;
const MAX_CUT_DB: f32 = 30.0;
/// The mix never gets louder than this, however much is playing.
const CEILING: f32 = 0.89;

/// An `f32` that the audio thread can read without waiting.
#[derive(Debug, Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, value: f32) {
        self.0.store(value.to_bits(), Relaxed);
    }
}

/// What the rest of the app can change about a voice, and learn from it.
#[derive(Debug)]
pub struct Controls {
    pub playing: AtomicBool,
    /// 0 to 100.
    pub volume: AtomicF32,
    /// Measured loudness. NaN until there is enough to go by.
    pub lufs: AtomicF32,
    pub level_loudness: Arc<AtomicBool>,
    /// Frames played so far, which is the clock the picture follows.
    pub played: AtomicU64,
    /// Frames of silence because the network was too slow.
    pub starved: AtomicU64,
    /// Fades out and goes away.
    pub removed: AtomicBool,
    /// Enough sound is waiting to start without a hiccup.
    pub sound_ready: AtomicBool,
    /// Sound waits for the first picture, so both begin together.
    pub picture_ready: AtomicBool,
    /// Everything has been decoded. What is buffered still has to play.
    pub decoded: AtomicBool,
    /// The last of it has been played.
    pub ended: AtomicBool,
}

impl Controls {
    pub fn new(volume: f32, playing: bool, level_loudness: Arc<AtomicBool>) -> Self {
        Self {
            playing: AtomicBool::new(playing),
            volume: AtomicF32::new(volume),
            lufs: AtomicF32::new(f32::NAN),
            level_loudness,
            played: AtomicU64::new(0),
            starved: AtomicU64::new(0),
            removed: AtomicBool::new(false),
            sound_ready: AtomicBool::new(false),
            picture_ready: AtomicBool::new(false),
            decoded: AtomicBool::new(false),
            ended: AtomicBool::new(false),
        }
    }

    pub fn correction_db(&self) -> f32 {
        let lufs = self.lufs.get();
        if self.level_loudness.load(Relaxed) && lufs.is_finite() {
            (TARGET_LUFS - lufs).clamp(-MAX_CUT_DB, MAX_BOOST_DB)
        } else {
            0.0
        }
    }

    /// Both the first picture and enough sound are there.
    pub fn is_ready(&self) -> bool {
        self.picture_ready.load(Relaxed) && self.sound_ready.load(Relaxed)
    }

    fn is_audible(&self) -> bool {
        self.playing.load(Relaxed) && !self.removed.load(Relaxed)
    }
}

/// Our own volume scale: even steps on the slider sound like even steps.
/// 50 is half as loud as 100, 25 is a quarter as loud, and 0 is silent.
pub fn volume_gain(volume: f32) -> f32 {
    // Something sounds half as loud at about -10 dB.
    let loudness = (volume / 100.0).clamp(0.0, 1.0);
    loudness.powf(10.0 / (20.0 * std::f32::consts::LOG10_2))
}

pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub struct Voice {
    pub samples: Consumer<f32>,
    pub controls: Arc<Controls>,
    gain: f32,
    correction: f32,
    started: bool,
}

impl Voice {
    pub fn new(samples: Consumer<f32>, controls: Arc<Controls>) -> Self {
        Self { samples, controls, gain: 0.0, correction: 1.0, started: false }
    }
}

/// Adds up the voices. Runs on the audio thread, so it never waits or allocates.
pub struct Mixer {
    incoming: Consumer<Voice>,
    /// Voices to be dropped elsewhere, because freeing memory can block.
    outgoing: Producer<Voice>,
    voices: Vec<Voice>,
    master: Arc<AtomicF32>,
    master_gain: f32,
    limiter_gain: f32,
    smoothing: f32,
    slow_smoothing: f32,
    release: f32,
}

/// The app's end of the mixer.
pub struct MixerHandle {
    incoming: Producer<Voice>,
    outgoing: Consumer<Voice>,
    pub master: Arc<AtomicF32>,
    pub sample_rate: u32,
}

impl MixerHandle {
    pub fn add(&mut self, voice: Voice) {
        while self.outgoing.pop().is_ok() {}
        let _ = self.incoming.push(voice);
    }
}

const MAX_VOICES: usize = 64;
/// A gain nobody can hear.
const SILENT: f32 = 1e-3;

pub fn mixer(sample_rate: u32) -> (Mixer, MixerHandle) {
    let (add, incoming) = RingBuffer::new(MAX_VOICES);
    let (outgoing, dropped) = RingBuffer::new(MAX_VOICES);
    let master = Arc::new(AtomicF32::new(100.0));
    let per_sample = |seconds: f32| 1.0 - (-1.0 / (seconds * sample_rate as f32)).exp();
    let mixer = Mixer {
        incoming,
        outgoing,
        voices: Vec::with_capacity(MAX_VOICES),
        master: master.clone(),
        master_gain: 0.0,
        limiter_gain: 1.0,
        smoothing: per_sample(0.01),
        slow_smoothing: per_sample(1.5),
        release: per_sample(0.4),
    };
    (mixer, MixerHandle { incoming: add, outgoing: dropped, master, sample_rate })
}

impl Mixer {
    /// Fills `out` with interleaved stereo.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        while self.voices.len() < MAX_VOICES
            && let Ok(voice) = self.incoming.pop()
        {
            self.voices.push(voice);
        }
        let mut index = 0;
        while index < self.voices.len() {
            let voice = &self.voices[index];
            if voice.controls.removed.load(Relaxed) && voice.gain < SILENT {
                let _ = self.outgoing.push(self.voices.swap_remove(index));
            } else {
                index += 1;
            }
        }

        for voice in &mut self.voices {
            let controls = &voice.controls;
            let audible = controls.is_audible();
            // Fade out before stopping, which avoids a click.
            if !audible && voice.gain < SILENT {
                voice.gain = 0.0;
                continue;
            }
            let correction = db_to_gain(controls.correction_db());
            if !voice.started {
                if !controls.is_ready() {
                    continue;
                }
                voice.started = true;
                voice.correction = correction;
            }
            let target = if audible { volume_gain(controls.volume.get()) } else { 0.0 };
            let wanted = out.len() / CHANNELS;
            let frames = wanted.min(voice.samples.slots() / CHANNELS);
            if let Ok(chunk) = voice.samples.read_chunk(frames * CHANNELS) {
                for (frame, sample) in
                    out.as_chunks_mut::<CHANNELS>().0.iter_mut().zip(chunk.into_iter().collect_frames())
                {
                    voice.gain += (target - voice.gain) * self.smoothing;
                    voice.correction += (correction - voice.correction) * self.slow_smoothing;
                    let gain = voice.gain * voice.correction;
                    frame[0] += sample[0] * gain;
                    frame[1] += sample[1] * gain;
                }
            }
            controls.played.fetch_add(frames as u64, Relaxed);
            if frames < wanted {
                if controls.decoded.load(Relaxed) {
                    controls.ended.store(true, Relaxed);
                } else {
                    controls.starved.fetch_add((wanted - frames) as u64, Relaxed);
                }
                // Nothing left to fade out with.
                if !audible {
                    voice.gain = 0.0;
                }
            }
        }

        let master = volume_gain(self.master.get());
        for frame in out.as_chunks_mut::<CHANNELS>().0 {
            self.master_gain += (master - self.master_gain) * self.smoothing;
            let peak = frame[0].abs().max(frame[1].abs()) * self.master_gain;
            let allowed = if peak > CEILING { CEILING / peak } else { 1.0 };
            // Turns down at once and comes back slowly.
            self.limiter_gain = if allowed < self.limiter_gain {
                allowed
            } else {
                self.limiter_gain + (allowed - self.limiter_gain) * self.release
            };
            for sample in frame {
                *sample *= self.master_gain * self.limiter_gain;
            }
        }
    }
}

/// Pairs up interleaved samples without allocating.
trait CollectFrames: Iterator<Item = f32> + Sized {
    fn collect_frames(mut self) -> impl Iterator<Item = [f32; 2]> {
        std::iter::from_fn(move || Some([self.next()?, self.next()?]))
    }
}
impl<I: Iterator<Item = f32>> CollectFrames for I {}

/// Runs the mix without playing it, for testing.
pub fn play_silently() -> MixerHandle {
    let (mut mixer, handle) = mixer(48_000);
    std::thread::spawn(move || {
        let began = std::time::Instant::now();
        let mut out = [0.0; 480 * CHANNELS];
        let mut tick = 0;
        loop {
            tick += 1;
            mixer.render(&mut out);
            std::thread::sleep((std::time::Duration::from_millis(10) * tick).saturating_sub(began.elapsed()));
        }
    });
    handle
}

/// Sends the mix to the default output. It plays for as long as the stream is kept.
pub fn play_on_speakers() -> Result<(cpal::Stream, MixerHandle), Box<dyn std::error::Error>> {
    let device = cpal::default_host().default_output_device().ok_or("no sound output")?;
    let config = device.default_output_config()?.config();
    let (mut mixer, handle) = mixer(config.sample_rate);
    let device_channels = usize::from(config.channels);
    let mut stereo = vec![0.0; 1 << 16];
    let stream = device.build_output_stream(
        config,
        move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
            let frames = out.len() / device_channels;
            let stereo = &mut stereo[..frames * CHANNELS];
            mixer.render(stereo);
            for (out, frame) in out.chunks_exact_mut(device_channels).zip(stereo.as_chunks::<CHANNELS>().0) {
                out.fill(0.0);
                if device_channels == 1 {
                    out[0] = (frame[0] + frame[1]) / 2.0;
                } else {
                    out[..CHANNELS].copy_from_slice(frame);
                }
            }
        },
        // When you switch to other speakers, macOS moves the sound there by itself.
        |error| {
            if error.kind() != cpal::ErrorKind::DeviceChanged {
                eprintln!("sound: {error}");
            }
        },
        None,
    )?;
    stream.play()?;
    Ok((stream, handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(handle: &mut MixerHandle, amplitude: f32, lufs: f32, level: bool, volume: f32) -> Arc<Controls> {
        let (mut write, read) = RingBuffer::new(RATE as usize * CHANNELS * 4);
        for n in 0..RATE * 4 {
            let sample = (n as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * amplitude;
            let _ = write.push(sample);
            let _ = write.push(sample);
        }
        let controls = Arc::new(Controls::new(volume, true, Arc::new(AtomicBool::new(level))));
        controls.lufs.set(lufs);
        controls.picture_ready.store(true, Relaxed);
        controls.sound_ready.store(true, Relaxed);
        handle.add(Voice::new(read, controls.clone()));
        controls
    }

    fn peak(mixer: &mut Mixer) -> f32 {
        let mut out = vec![0.0; RATE as usize * CHANNELS];
        mixer.render(&mut out);
        out[out.len() / 2..].iter().fold(0.0, |peak, sample| sample.abs().max(peak))
    }

    #[test]
    fn half_the_slider_is_half_as_loud() {
        assert_eq!(volume_gain(0.0), 0.0);
        assert_eq!(volume_gain(100.0), 1.0);
        assert!((20.0 * volume_gain(50.0).log10() + 10.0).abs() < 0.01);
        assert!((20.0 * volume_gain(25.0).log10() + 20.0).abs() < 0.01);
    }

    #[test]
    fn loud_and_quiet_videos_end_up_equal() {
        let levels = [(0.5, -10.0), (0.05, -30.0)].map(|(amplitude, lufs)| {
            let (mut mixer, mut handle) = mixer(RATE);
            tone(&mut handle, amplitude, lufs, true, 100.0);
            peak(&mut mixer)
        });
        assert!((levels[0] / levels[1] - 1.0).abs() < 0.02, "{levels:?}");
    }

    #[test]
    fn many_loud_videos_never_clip() {
        let (mut mixer, mut handle) = mixer(RATE);
        for _ in 0..8 {
            tone(&mut handle, 1.0, f32::NAN, false, 100.0);
        }
        let peak = peak(&mut mixer);
        assert!(peak <= CEILING + 1e-3 && peak > 0.8, "{peak}");
    }

    #[test]
    fn a_paused_video_stops_its_clock() {
        let (mut mixer, mut handle) = mixer(RATE);
        let controls = tone(&mut handle, 0.5, f32::NAN, false, 100.0);
        peak(&mut mixer);
        controls.playing.store(false, Relaxed);
        for _ in 0..100 {
            mixer.render(&mut [0.0; 1024]);
        }
        let stopped_at = controls.played.load(Relaxed);
        assert_eq!(peak(&mut mixer), 0.0);
        assert_eq!(controls.played.load(Relaxed), stopped_at);
        controls.playing.store(true, Relaxed);
        assert!(peak(&mut mixer) > 0.4);
    }
}
