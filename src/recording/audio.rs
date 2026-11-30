//! The sound half of a recording: the microphone captured while the **avatar** is shown, resampled
//! to a steady 48 kHz stereo stream, and encoded to AAC for the MP4's audio track.
//!
//! **Lip sync.** The sound belongs to the avatar, not to the recording: the microphone runs with the
//! camera (both started by `avatar show`), so picture and voice come from one source on one clock —
//! the camera feed's. Each microphone packet is stamped (seconds since the capture began) so the
//! recorder can cut out exactly the span its video covers; samples before that span are dropped, a
//! gap is filled with silence, and the stream is cut or padded to the video's length, so the voice
//! never drifts from the lips over a long take. The AAC encoder's start-up delay is trimmed too.
//!
//! The capture runs on cpal's callback thread and only pushes into a shared buffer; nothing blocks
//! the drawing. Encoding happens once, at stop, on the recorder thread.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The audio track is always this: 48 kHz stereo, the rate AAC and every player handle best.
pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// AAC-LC works a frame of this many samples (per channel) at a time.
const AAC_FRAME: usize = 1024;

/// A running microphone capture (started with the avatar's camera). Dropping it stops the capture.
/// The cpal stream is not `Send`, so this stays on the main thread; the captured sound is reached
/// through [`Microphone::shared`], an [`Arc`] a recorder's encoder thread can hold.
pub struct Microphone {
    shared: Arc<MicShared>,
    _stream: cpal::Stream,
}

/// The captured sound, shared with whoever reads it (the recorder's encoder thread). Holds no cpal
/// type, so it is `Send`/`Sync`.
pub struct MicShared {
    buffer: Mutex<Captured>,
    /// The moment capture began: the zero of the stamps, so a recording can line its video span up.
    start: Instant,
}

/// What the capture thread has gathered.
#[derive(Default)]
struct Captured {
    /// Interleaved stereo samples at [`SAMPLE_RATE`].
    samples: Vec<f32>,
    /// A problem the capture thread hit, if any.
    error: Option<String>,
}

impl Microphone {
    /// Open the default input device and start capturing (48 kHz stereo).
    pub fn start() -> Result<Microphone, String> {
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or("no microphone found")?;
        let config = device.default_input_config().map_err(|e| format!("the microphone has no usable format: {e}"))?;
        let in_rate = config.sample_rate().0;
        let in_channels = config.channels() as usize;
        let shared = Arc::new(MicShared { buffer: Mutex::new(Captured::default()), start: Instant::now() });
        let buf = shared.clone();
        let sample_format = config.sample_format();
        let err_buf = shared.clone();
        let on_error = move |e: cpal::StreamError| {
            if let Ok(mut c) = err_buf.buffer.lock() {
                c.error.get_or_insert_with(|| format!("the microphone stopped: {e}"));
            }
        };
        // one resampler state kept across packets, so samples line up seamlessly
        let mut resampler = Resampler::new(in_rate, in_channels);
        let config: cpal::StreamConfig = config.into();
        let mut feed = move |mono_stereo: &[f32]| {
            if let Ok(mut c) = buf.buffer.lock() {
                resampler.push(mono_stereo, &mut c.samples);
            }
        };
        // cpal hands samples in the device's format; we take f32/i16/u16 and feed interleaved f32
        let stream = match sample_format {
            cpal::SampleFormat::F32 => device.build_input_stream(&config, move |d: &[f32], _: &_| feed(d), on_error, None),
            cpal::SampleFormat::I16 => {
                let mut tmp = Vec::new();
                device.build_input_stream(&config, move |d: &[i16], _: &_| { tmp.clear(); tmp.extend(d.iter().map(|s| *s as f32 / 32768.0)); feed(&tmp); }, on_error, None)
            }
            cpal::SampleFormat::U16 => {
                let mut tmp = Vec::new();
                device.build_input_stream(&config, move |d: &[u16], _: &_| { tmp.clear(); tmp.extend(d.iter().map(|s| (*s as f32 - 32768.0) / 32768.0)); feed(&tmp); }, on_error, None)
            }
            other => return Err(format!("the microphone's sample format {other:?} is not supported")),
        }
        .map_err(|e| format!("cannot open the microphone: {e}"))?;
        stream.play().map_err(|e| format!("cannot start the microphone: {e}"))?;
        Ok(Microphone { shared, _stream: stream })
    }

    /// The captured sound, to hand to a recorder's encoder thread (the cpal stream stays here).
    pub fn shared(&self) -> Arc<MicShared> {
        self.shared.clone()
    }

    /// Any problem the capture hit so far (so the avatar can show it, like the camera's).
    pub fn error(&self) -> Option<String> {
        self.shared.buffer.lock().ok().and_then(|c| c.error.clone())
    }
}

impl MicShared {
    /// Seconds since the microphone began capturing (the zero of its samples).
    pub fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// The stereo samples at [`SAMPLE_RATE`] for the span `from`..`to` (seconds since the microphone
    /// began), laid exactly on it: a gap at the front becomes silence, and the result lasts exactly
    /// `to - from`. For the recorder, which knows that span from its video.
    pub fn take_span(&self, from: f64, to: f64) -> Result<Vec<f32>, String> {
        let c = self.buffer.lock().map_err(|_| "the microphone buffer was lost")?;
        if let Some(e) = &c.error {
            return Err(e.clone());
        }
        Ok(align(&c.samples, from, to))
    }
}

/// Lay captured samples (interleaved stereo at [`SAMPLE_RATE`], the first at second 0 of the capture)
/// on the span `from`..`to` (seconds): trim or pad the front so the result begins at `from`, then cut
/// or pad the end so it lasts exactly `to - from`.
fn align(samples: &[f32], from: f64, to: f64) -> Vec<f32> {
    let want_frames = ((to - from).max(0.0) * SAMPLE_RATE as f64).round() as usize;
    let want = want_frames * CHANNELS;
    let offset_frames = (from * SAMPLE_RATE as f64).round() as isize;
    let mut out = vec![0.0f32; want];
    for f in 0..want_frames {
        let src = offset_frames + f as isize;
        if src < 0 {
            continue; // before the capture began: silence
        }
        let si = src as usize * CHANNELS;
        if si + CHANNELS <= samples.len() {
            out[f * CHANNELS..f * CHANNELS + CHANNELS].copy_from_slice(&samples[si..si + CHANNELS]);
        }
    }
    out
}

/// Turns a device's samples (any rate, mono or stereo) into interleaved stereo at [`SAMPLE_RATE`] by
/// linear resampling, keeping a fractional read position across packets so there are no clicks.
struct Resampler {
    in_rate: u32,
    in_channels: usize,
    /// The last input frame of the previous packet (left, right), to interpolate across the seam.
    last: [f32; 2],
    /// Fractional position into the current packet, in input frames.
    pos: f64,
    have_last: bool,
}

impl Resampler {
    fn new(in_rate: u32, in_channels: usize) -> Resampler {
        Resampler { in_rate: in_rate.max(1), in_channels: in_channels.max(1), last: [0.0; 2], pos: 0.0, have_last: false }
    }

    /// Resample one packet of interleaved samples into `out` (interleaved stereo at [`SAMPLE_RATE`]).
    fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        let ch = self.in_channels;
        let frames = input.len() / ch;
        if frames == 0 {
            return;
        }
        let frame = |i: usize| -> [f32; 2] {
            let base = i * ch;
            if ch == 1 {
                [input[base], input[base]]
            } else {
                [input[base], input[base + 1]]
            }
        };
        let step = self.in_rate as f64 / SAMPLE_RATE as f64;
        // read position 0 means "the seam between last packet's end and this packet's start"
        if !self.have_last {
            self.last = frame(0);
            self.have_last = true;
        }
        while self.pos < frames as f64 {
            let i = self.pos.floor() as isize;
            let frac = (self.pos - i as f64) as f32;
            let a = if i < 0 { self.last } else { frame(i as usize) };
            let b = if (i + 1) < frames as isize { frame((i + 1) as usize) } else { frame(frames - 1) };
            out.push(a[0] + (b[0] - a[0]) * frac);
            out.push(a[1] + (b[1] - a[1]) * frac);
            self.pos += step;
        }
        self.pos -= frames as f64; // carry the fraction into the next packet
        self.last = frame(frames - 1);
    }
}

/// AAC-LC encode interleaved stereo `samples` at [`SAMPLE_RATE`] into (encoded frames, frame
/// duration in samples). The encoder's start-up delay is dropped so the sound starts at time zero.
/// Each returned item is one access unit (one `AAC_FRAME` of audio).
pub fn encode_aac(samples: &[f32], bitrate: u32) -> Result<Vec<Vec<u8>>, String> {
    use fdk_aac::enc::{AudioObjectType, BitRate, ChannelMode, Encoder, EncoderParams, Transport};
    let enc = Encoder::new(EncoderParams {
        bit_rate: BitRate::Cbr(bitrate),
        sample_rate: SAMPLE_RATE,
        transport: Transport::Raw,
        channels: ChannelMode::Stereo,
        audio_object_type: AudioObjectType::Mpeg4LowComplexity,
    })
    .map_err(|e| format!("cannot start the AAC encoder: {e}"))?;
    let delay = enc.info().map_err(|e| format!("AAC info failed: {e}"))?.nDelay as usize;
    // to i16, with `delay` silent frames appended so the encoder's priming can be dropped at the end
    let mut pcm: Vec<i16> = samples.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
    pcm.extend(std::iter::repeat(0).take(delay * CHANNELS));
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut buf = vec![0u8; 8192];
    let mut at = 0usize;
    while at + AAC_FRAME * CHANNELS <= pcm.len() {
        let info = enc.encode(&pcm[at..], &mut buf).map_err(|e| format!("AAC encoding failed: {e}"))?;
        at += info.input_consumed;
        if info.output_size > 0 {
            frames.push(buf[..info.output_size].to_vec());
        }
        if info.input_consumed == 0 {
            break; // the encoder wants a full frame; nothing more fits
        }
    }
    // drop the leading primed access units (the encoder's delay, rounded up to whole AAC frames)
    let skip = delay.div_ceil(AAC_FRAME);
    Ok(frames.split_off(skip.min(frames.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_within_the_capture_is_returned_and_trimmed_to_length() {
        // 2 s captured; the video covers 0.5 s .. 1.5 s of it
        let mut captured = vec![0.0f32; (SAMPLE_RATE as usize / 2) * CHANNELS]; // 0.5 s of silence
        captured.extend(std::iter::repeat(0.3).take((SAMPLE_RATE as usize * 3 / 2) * CHANNELS)); // then 1.5 s tone
        let out = align(&captured, 0.5, 1.5);
        assert_eq!(out.len(), SAMPLE_RATE as usize * CHANNELS, "exactly one second");
        assert!((out[0] - 0.3).abs() < 1e-6, "the span begins at 0.5 s, on the tone");
        assert!((out[out.len() - 1] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn a_span_reaching_past_the_capture_is_padded_with_silence() {
        // only 0.3 s captured, but the video covers 0 .. 1 s: the rest is silence (not a drift)
        let captured = vec![0.9f32; (SAMPLE_RATE as usize * 3 / 10) * CHANNELS];
        let out = align(&captured, 0.0, 1.0);
        assert_eq!(out.len(), SAMPLE_RATE as usize * CHANNELS, "exactly one second");
        assert!((out[0] - 0.9).abs() < 1e-6, "starts on the captured tone");
        assert_eq!(out[out.len() - 1], 0.0, "silence once the capture ran out");
    }

    #[test]
    fn a_mono_48k_packet_passes_through_as_stereo() {
        let mut r = Resampler::new(48_000, 1);
        let mut out = Vec::new();
        r.push(&[0.5, 0.5, 0.5, 0.5], &mut out);
        // 4 mono frames at the target rate → about 4 stereo frames, each channel the mono value
        assert!(out.len() >= 6 && out.len() <= 8, "about four stereo frames: {}", out.len());
        assert!(out.chunks(2).all(|f| (f[0] - f[1]).abs() < 1e-6), "mono copied to both channels");
    }

    #[test]
    fn resampling_44k_to_48k_grows_the_sample_count() {
        let mut r = Resampler::new(44_100, 2);
        let mut out = Vec::new();
        let packet: Vec<f32> = (0..441 * 2).map(|i| (i as f32 * 0.01).sin()).collect(); // 441 stereo frames
        r.push(&packet, &mut out);
        let got = out.len() / CHANNELS;
        assert!((470..=490).contains(&got), "441 frames at 44.1k become ~480 at 48k: {got}");
    }

    #[test]
    fn a_half_second_tone_encodes_to_aac_frames() {
        // half a second of a 440 Hz stereo tone → a handful of AAC access units
        let n = SAMPLE_RATE as usize / 2;
        let pcm: Vec<f32> = (0..n).flat_map(|i| { let s = (i as f32 / SAMPLE_RATE as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.5; [s, s] }).collect();
        let frames = encode_aac(&pcm, 128_000).expect("encodes");
        // 0.5 s is about 23 frames of 1024 samples; allow slack for the trimmed encoder delay
        assert!((15..=30).contains(&frames.len()), "about 23 AAC frames: {}", frames.len());
        assert!(frames.iter().all(|f| !f.is_empty()), "every access unit has bytes");
    }
}
