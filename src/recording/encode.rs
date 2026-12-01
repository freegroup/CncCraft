//! The encoding half of a recording: pictures in, an H.264 video track in an MP4 file out.
//!
//! OpenH264 hands back each frame as NAL units in "Annex B" form (each behind a start code); an MP4
//! file wants them length-prefixed ("AVCC"), and the sequence and picture parameter sets (SPS, PPS)
//! not in the samples but in the track's header. So the track is added when the first frame (always
//! a keyframe) has given those two, and every frame's other NAL units become one sample.

use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, FrameType, IntraFramePeriod, MatrixCoefficients, QpRange, VuiConfig};
use openh264::formats::{RgbaSliceU8, YUVBuffer};
use openh264::OpenH264API;
use std::io::{BufWriter, Write};

/// The MP4 track's clock: ticks per second.
const TIMESCALE: u32 = 90_000;

/// Samples per channel in one AAC-LC access unit — the audio track's sample duration.
const AUDIO_FRAME_SAMPLES: u32 = 1024;

/// The coarsest quantiser the encoder may use (0 = lossless … 51 = coarsest). Around 30 a program
/// window still reads cleanly; above it small text and thin lines start to smear.
const MAX_QP: u8 = 30;

/// How the colours are coded, written into the stream so players convert them back exactly. The
/// window is sRGB (BT.709 primaries); OpenH264's RGB→YUV step uses the BT.601 matrix in limited
/// range (16–235). Without this a player guesses — usually BT.709 — and the colours come out a
/// little off and dull.
const COLOURS: VuiConfig = VuiConfig::bt709().matrix_coefficients(MatrixCoefficients::Smpte170M).full_range(false);

/// The largest picture OpenH264 encodes: 3840 pixels along its long side and 2160 along its short
/// side (a lying or a standing 4K frame). Anything bigger is refused when the first frame is encoded.
const ENCODER_LONG_SIDE: f64 = 3840.0;
const ENCODER_SHORT_SIDE: f64 = 2160.0;

/// The size of the video for pictures of `size` (pixels): kept as it is when it fits, else scaled
/// down — by exactly as much as needed, keeping its proportions — until its longest side fits
/// `max_side` and the whole picture fits the encoder's limit (a 3456 × 2234 Retina window becomes
/// 3340 × 2160, not half size). Then trimmed to even numbers (H.264 works in 2×2 blocks of colour).
pub(super) fn video_size(size: [usize; 2], max_side: u32) -> (u32, u32) {
    let (w, h) = (size[0].max(1) as f64, size[1].max(1) as f64);
    let (long, short) = (w.max(h), w.min(h));
    let scale = 1f64.min(max_side as f64 / long).min(ENCODER_LONG_SIDE / long).min(ENCODER_SHORT_SIDE / short);
    // (a hair added before rounding down, so an exact ratio such as 1440 · 1500/2160 = 1000 is not
    // lost to floating point as 999.9999…)
    let even = |v: f64| (((v * scale + 1e-6).floor() as u32) & !1).max(2);
    (even(w), even(h))
}

/// For each of `dst` cells along one axis, the `src` cells it covers and what share of it each
/// makes up (the shares add up to one). Averaging over the covered area shrinks a picture by any
/// factor, not only whole ones, and never drops a thin line that falls between two samples.
fn coverage(src: usize, dst: usize) -> Vec<Vec<(usize, f32)>> {
    let step = src as f64 / dst.max(1) as f64;
    (0..dst)
        .map(|i| {
            let (a, b) = (i as f64 * step, (i + 1) as f64 * step);
            (a.floor() as usize..(b.ceil() as usize).min(src))
                .filter_map(|j| {
                    let part = (b.min(j as f64 + 1.0) - a.max(j as f64)) / step;
                    (part > 1e-9).then_some((j, part as f32))
                })
                .collect()
        })
        .collect()
}

/// `image` resampled to `w` × `h` RGBA bytes by area averaging (see [`coverage`]). The output
/// rows are shared out over several threads (each holding one row of sums), since shrinking a 4K
/// picture on one core takes longer than a frame lasts.
fn resample(image: &egui::ColorImage, w: usize, h: usize) -> Vec<u8> {
    let (cols, rows) = (coverage(image.size[0], w), coverage(image.size[1], h));
    let mut out = vec![255u8; w * h * 4]; // alpha stays 255: a video has no transparency
    let band = h.div_ceil(threads()).max(1);
    std::thread::scope(|s| {
        for (i, chunk) in out.chunks_mut(band * w * 4).enumerate() {
            let (cols, rows) = (&cols, &rows[i * band..]);
            s.spawn(move || resample_rows(image, cols, rows, w, chunk));
        }
    });
    out
}

/// Fill `out` (whole output rows, `w` pixels each) from the source rows each of `rows` covers.
fn resample_rows(image: &egui::ColorImage, cols: &[Vec<(usize, f32)>], rows: &[Vec<(usize, f32)>], w: usize, out: &mut [u8]) {
    let iw = image.size[0];
    let mut line = vec![0f32; iw * 3];
    for (y, row) in rows.iter().take(out.len() / (w * 4)).enumerate() {
        // the source rows this output row covers, blended into one
        line.fill(0.0);
        for &(sy, wy) in row {
            for (x, c) in image.pixels[sy * iw..(sy + 1) * iw].iter().enumerate() {
                let [r, g, b, _] = c.to_array();
                line[x * 3] += r as f32 * wy;
                line[x * 3 + 1] += g as f32 * wy;
                line[x * 3 + 2] += b as f32 * wy;
            }
        }
        // then the columns of that blended row
        for (x, col) in cols.iter().enumerate() {
            let mut sum = [0f32; 3];
            for &(sx, wx) in col {
                for (k, s) in sum.iter_mut().enumerate() {
                    *s += line[sx * 3 + k] * wx;
                }
            }
            let at = (y * w + x) * 4;
            for (k, s) in sum.iter().enumerate() {
                out[at + k] = s.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// The most threads the encoder and the picture shrinking use: more brings little for one video
/// and would only take cores from the program being recorded.
const MAX_THREADS: usize = 8;
/// The largest slice of a frame in bytes. The encoder only works on several cores when a frame is
/// cut into slices; size-limited slices are standard H.264 that every player decodes.
const SLICE_BYTES: u32 = 60_000;

/// How many threads to use: the machine's cores, at most [`MAX_THREADS`].
fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).min(MAX_THREADS)
}

/// The encoder settings for a recording of `width` × `height` pixels at `fps`. Every frame must be
/// done within one frame time (33 ms at 30 fps) or the recorder has to hold a picture for several
/// frames and the cursor judders — so speed matters as much as sharpness here. Measured at
/// 2880 × 2160: OpenH264's screen-content mode took 31 ms a frame for no sharper picture, the
/// default (camera) mode 10 ms, and with its threads 5 ms.
fn encoder_config(width: u32, height: u32, fps: u32) -> EncoderConfig {
    // a sixth of a bit per pixel; flat areas cost almost nothing, so the file stays small where the
    // picture is calm and the bits go where something changes
    let bps = (width as u64 * height as u64 * fps as u64 / 6).clamp(2_000_000, 50_000_000) as u32;
    // start from the encoder's defaults (a known-good set, tuned for speed) and change only what
    // the video needs
    EncoderConfig::new()
        .bitrate(BitRate::from_bps(bps))
        // never quantise coarser than this: text and 1-pixel lines stay sharp even when much changes
        // at once (a zoom, a pan) and the rate control would otherwise blur the frame
        .qp(QpRange::new(10, MAX_QP))
        .max_frame_rate(FrameRate::from_hz(fps as f32))
        // every picture we hand over is a frame of the video: the recorder already paces them
        .skip_frames(false)
        // several cores at once (they need the frame cut into slices)
        .num_threads(threads() as u16)
        .max_slice_len(SLICE_BYTES)
        // a keyframe every two seconds so a player can seek
        .intra_frame_period(IntraFramePeriod::from_num_frames(fps * 2))
        // say how the colours are coded, so players convert them back exactly (see `COLOURS`)
        .vui(COLOURS)
}

/// A video being written.
pub(super) struct Video {
    encoder: Encoder,
    mp4: Option<mp4::Mp4Writer<BufWriter<std::fs::File>>>,
    /// Held until the first frame gives the parameter sets the track header needs.
    file: Option<BufWriter<std::fs::File>>,
    width: u32,
    height: u32,
    fps: u32,
    frames: u64,
}

impl Video {
    pub(super) fn new(file: BufWriter<std::fs::File>, width: u32, height: u32, fps: u32) -> Result<Video, String> {
        let encoder = Encoder::with_api_config(OpenH264API::from_source(), encoder_config(width, height, fps)).map_err(|e| format!("cannot start the H.264 encoder: {e}"))?;
        Ok(Video { encoder, mp4: None, file: Some(file), width, height, fps, frames: 0 })
    }

    /// A picture as RGBA bytes at the video's size: copied as it is when the sizes match (the usual
    /// case, every pixel sharp), else resampled to fit by area averaging — also when the window
    /// changed size while recording.
    pub(super) fn picture(&self, image: &egui::ColorImage) -> Vec<u8> {
        let (w, h) = (self.width as usize, self.height as usize);
        if image.size != [w, h] {
            return resample(image, w, h);
        }
        let mut out = vec![0u8; w * h * 4];
        for (px, c) in out.as_chunks_mut::<4>().0.iter_mut().zip(&image.pixels) {
            px.copy_from_slice(&c.to_array());
            px[3] = 255; // a video has no transparency
        }
        out
    }

    /// Encode one video frame from `rgba` (at the video's size) and write it.
    pub(super) fn push(&mut self, rgba: &[u8]) -> Result<(), String> {
        let yuv = YUVBuffer::from_rgba8_source(RgbaSliceU8::new(rgba, (self.width as usize, self.height as usize)));
        let stream = self.encoder.encode(&yuv).map_err(|e| format!("encoding failed: {e}"))?;
        let keyframe = matches!(stream.frame_type(), FrameType::IDR | FrameType::I);
        let (mut sps, mut pps, mut sample) = (None, None, Vec::new());
        for l in 0..stream.num_layers() {
            let Some(layer) = stream.layer(l) else { continue };
            for n in 0..layer.nal_count() {
                let Some(nal) = layer.nal_unit(n).map(strip_start_code) else { continue };
                match nal.first().map(|b| b & 0x1f) {
                    Some(7) => sps = Some(nal.to_vec()),
                    Some(8) => pps = Some(nal.to_vec()),
                    Some(_) => {
                        sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                        sample.extend_from_slice(nal);
                    }
                    None => {}
                }
            }
        }
        if self.mp4.is_none() {
            // the first frame: start the file with a track built from its parameter sets
            let (Some(sps), Some(pps)) = (sps, pps) else { return Err("the encoder gave no parameter sets".into()) };
            self.mp4 = Some(self.start_file(sps, pps)?);
        }
        if sample.is_empty() {
            return Err("the encoder gave an empty frame".into());
        }
        let duration = TIMESCALE / self.fps;
        let mp4_sample = mp4::Mp4Sample { start_time: self.frames * duration as u64, duration, rendering_offset: 0, is_sync: keyframe, bytes: bytes::Bytes::from(sample) };
        self.mp4.as_mut().expect("started above").write_sample(1, &mp4_sample).map_err(|e| format!("writing the video failed: {e}"))?;
        self.frames += 1;
        Ok(())
    }

    /// Add the audio track and write its AAC frames (each one access unit of
    /// [`AAC_FRAME`](super::audio) samples at the audio sample rate, `bitrate` bits per second). Call
    /// after at least one video frame (the file must be started) and before [`finish`](Self::finish).
    pub(super) fn add_audio(&mut self, frames: &[Vec<u8>], bitrate: u32) -> Result<(), String> {
        let Some(mp4) = self.mp4.as_mut() else { return Err("no video frame before the audio".into()) };
        if frames.is_empty() {
            return Ok(());
        }
        let track = mp4::TrackConfig {
            track_type: mp4::TrackType::Audio,
            timescale: super::audio::SAMPLE_RATE,
            language: "und".into(),
            media_conf: mp4::MediaConfig::AacConfig(mp4::AacConfig {
                bitrate,
                profile: mp4::AudioObjectType::AacLowComplexity,
                freq_index: mp4::SampleFreqIndex::Freq48000,
                chan_conf: mp4::ChannelConfig::Stereo,
            }),
        };
        mp4.add_track(&track).map_err(|e| format!("writing the sound failed: {e}"))?;
        // the audio track is the second one; tracks are numbered from 1
        let track_id = 2;
        let per = AUDIO_FRAME_SAMPLES;
        for (i, frame) in frames.iter().enumerate() {
            let sample = mp4::Mp4Sample { start_time: (i as u64) * per as u64, duration: per, rendering_offset: 0, is_sync: true, bytes: bytes::Bytes::from(frame.clone()) };
            mp4.write_sample(track_id, &sample).map_err(|e| format!("writing the sound failed: {e}"))?;
        }
        Ok(())
    }

    /// How many video frames have been written so far.
    pub(super) fn frame_count(&self) -> u64 {
        self.frames
    }

    fn start_file(&mut self, sps: Vec<u8>, pps: Vec<u8>) -> Result<mp4::Mp4Writer<BufWriter<std::fs::File>>, String> {
        let brand = |s: &str| s.parse::<mp4::FourCC>().expect("a four-letter brand");
        let config = mp4::Mp4Config { major_brand: brand("isom"), minor_version: 512, compatible_brands: vec![brand("isom"), brand("iso2"), brand("avc1"), brand("mp41")], timescale: 1000 };
        let file = self.file.take().ok_or("the file is already in use")?;
        let mut writer = mp4::Mp4Writer::write_start(file, &config).map_err(|e| format!("writing the video failed: {e}"))?;
        let track = mp4::TrackConfig {
            track_type: mp4::TrackType::Video,
            timescale: TIMESCALE,
            language: "und".into(),
            media_conf: mp4::MediaConfig::AvcConfig(mp4::AvcConfig { width: self.width as u16, height: self.height as u16, seq_param_set: sps, pic_param_set: pps }),
        };
        writer.add_track(&track).map_err(|e| format!("writing the video failed: {e}"))?;
        Ok(writer)
    }

    /// Close the file; returns (frames, width, height).
    pub(super) fn finish(mut self) -> Result<(u64, u32, u32), String> {
        let mut writer = self.mp4.take().ok_or("no frame was encoded")?;
        writer.write_end().map_err(|e| format!("finishing the video failed: {e}"))?;
        writer.into_writer().flush().map_err(|e| format!("finishing the video failed: {e}"))?;
        Ok((self.frames, self.width, self.height))
    }
}

/// A NAL unit without its Annex B start code (`00 00 01` or `00 00 00 01`).
fn strip_start_code(nal: &[u8]) -> &[u8] {
    if nal.starts_with(&[0, 0, 0, 1]) {
        &nal[4..]
    } else if nal.starts_with(&[0, 0, 1]) {
        &nal[3..]
    } else {
        nal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_window_is_shrunk_just_enough_and_sizes_are_even() {
        assert_eq!(video_size([2800, 1698], 1920), (1920, 1164));
        assert_eq!(video_size([1400, 849], 1920), (1400, 848));
        assert_eq!(video_size([1080, 1920], 1920), (1080, 1920));
        assert_eq!(video_size([4000, 2000], 1920), (1920, 960));
    }

    #[test]
    fn a_window_too_big_for_the_encoder_is_shrunk_to_its_limit() {
        // a full-screen window on a 16-inch Retina screen: its long side fits, its height does not
        assert_eq!(video_size([3456, 2234], 3840), (3340, 2160));
        assert_eq!(video_size([2234, 3456], 3840), (2160, 3340), "standing the other way round");
        assert_eq!(video_size([7680, 4320], 3840), (3840, 2160), "an 8K window becomes exactly 4K");
        // a script's `window width=1600 height=1200` on a Retina screen: 3200 × 2400 pixels — the long
        // side fits 3840, the 2400 high one does not (this failed as "Encoder max resolution …")
        assert_eq!(video_size([3200, 2400], 3840), (2880, 2160));
    }

    #[test]
    fn the_encoder_takes_the_largest_sizes_we_make() {
        // what failed in a real recording: OpenH264 refuses anything beyond 3840 × 2160
        for (w, h) in [video_size([3456, 2234], 3840), video_size([2234, 3456], 3840), video_size([7680, 4320], 3840), video_size([3200, 2400], 3840)] {
            let mut enc = Encoder::with_api_config(OpenH264API::from_source(), encoder_config(w, h, 30)).unwrap();
            let rgba = vec![200u8; (w * h * 4) as usize];
            let yuv = YUVBuffer::from_rgba8_source(RgbaSliceU8::new(&rgba, (w as usize, h as usize)));
            assert!(enc.encode(&yuv).is_ok(), "{w} × {h} encodes");
        }
    }

    #[test]
    fn resampling_averages_the_area_and_keeps_thin_lines() {
        // halving is the plain 2 × 2 average
        let mut img = egui::ColorImage::new([4, 2], egui::Color32::WHITE);
        img.pixels[0] = egui::Color32::BLACK;
        img.pixels[4] = egui::Color32::BLACK;
        let out = resample(&img, 2, 1);
        assert_eq!(&out[0..4], &[128, 128, 128, 255], "two black of four pixels: mid grey");
        assert_eq!(&out[4..8], &[255, 255, 255, 255]);
        // shrinking by a fraction: a 1-pixel line is never lost between two samples
        let mut line = egui::ColorImage::new([10, 1], egui::Color32::WHITE);
        line.pixels[5] = egui::Color32::BLACK;
        let out = resample(&line, 9, 1);
        let darkest = out.chunks(4).map(|p| p[0]).min().unwrap();
        // it may straddle two output pixels, so at least half its darkness lands in one of them
        assert!(darkest <= 128, "the line still shows clearly (darkest {darkest})");
    }

    #[test]
    fn a_retina_window_keeps_its_full_size_by_default() {
        // the size the app's window has on a Retina screen: no halving any more
        assert_eq!(video_size([2800, 1720], crate::recording::DEFAULT_MAX_SIDE), (2800, 1720));
    }

    /// A picture like a program window, panned `shift` pixels to the left: white, with 1-pixel
    /// lines, small dark "letters" (2-pixel strokes) and a coloured line — the details that smear
    /// first.
    fn screen_like(w: usize, h: usize, shift: usize) -> Vec<u8> {
        let mut rgba = vec![255u8; w * h * 4];
        let mut set = |x: usize, y: usize, c: [u8; 3]| {
            let at = (y * w + x) * 4;
            rgba[at..at + 3].copy_from_slice(&c);
        };
        for y in 0..h {
            for px in 0..w {
                let x = px + shift;
                if x % 24 == 0 || y % 24 == 0 {
                    set(px, y, [40, 40, 40]); // thin grid lines
                }
                if (40..60).contains(&y) && x % 6 < 2 && x > 40 {
                    set(px, y, [20, 20, 30]); // a row of narrow letter strokes
                }
                if y == 120 + x / 8 % 200 && x > 30 {
                    set(px, y, [60, 120, 220]); // a blue drawing line
                }
            }
        }
        rgba
    }

    /// Every second pixel in each direction, each the average of its 2 × 2 block: how a Retina
    /// window used to be shrunk before encoding.
    fn halve(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
        let (hw, hh) = (w / 2, h / 2);
        let mut out = vec![255u8; hw * hh * 4];
        for y in 0..hh {
            for x in 0..hw {
                for k in 0..3 {
                    let at = |dx: usize, dy: usize| rgba[((2 * y + dy) * w + 2 * x + dx) * 4 + k] as u32;
                    out[(y * hw + x) * 4 + k] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8;
                }
            }
        }
        out
    }

    /// Record a short pan across a window of `w` × `h` pixels with `config`, the video `shrink`-ed
    /// to half size or not, decode it again and show it at the window's size (a player stretches a
    /// half-size video back up). Returns the mean error per channel (of 255) of the last frame
    /// against the window — what a viewer sees after the encoder had to chase motion for a while.
    fn seen_error(w: usize, h: usize, shrink: bool, config: EncoderConfig) -> f64 {
        let (vw, vh) = if shrink { (w / 2, h / 2) } else { (w, h) };
        let mut enc = Encoder::with_api_config(OpenH264API::from_source(), config).unwrap();
        let mut dec = openh264::decoder::Decoder::new().unwrap();
        let mut error = f64::NAN;
        for frame in 0..10 {
            let window = screen_like(w, h, frame * 7);
            let video = if shrink { halve(&window, w, h) } else { window.clone() };
            let yuv = YUVBuffer::from_rgba8_source(RgbaSliceU8::new(&video, (vw, vh)));
            let bits = enc.encode(&yuv).unwrap().to_vec();
            let Some(pic) = dec.decode(&bits).unwrap() else { continue };
            let mut back = vec![0u8; vw * vh * 4];
            pic.write_rgba8(&mut back);
            let mut sum = 0u64;
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = if shrink { (x / 2, y / 2) } else { (x, y) };
                    for k in 0..3 {
                        sum += (window[(y * w + x) * 4 + k] as i32 - back[(sy * vw + sx) * 4 + k] as i32).unsigned_abs() as u64;
                    }
                }
            }
            error = sum as f64 / (w * h * 3) as f64;
        }
        error
    }

    #[test]
    fn a_retina_recording_shows_the_window_sharper_than_before() {
        // a Retina-like window (two pixels per point), scaled down here to keep the test quick
        let (w, h) = (1280, 800);
        let ours = seen_error(w, h, false, encoder_config(w as u32, h as u32, 30));
        // what recordings did before: halve the window, encode with the camera defaults at a tenth
        // of a bit per pixel
        let (hw, hh) = (w / 2, h / 2);
        let before = EncoderConfig::new()
            .bitrate(BitRate::from_bps((hw * hh * 30 / 10).max(1_500_000) as u32))
            .max_frame_rate(FrameRate::from_hz(30.0))
            .intra_frame_period(IntraFramePeriod::from_num_frames(60));
        let old = seen_error(w, h, true, before);
        assert!(ours < 1.5, "lines and letters come back nearly unchanged (mean error {ours:.2} of 255)");
        assert!(ours * 3.0 < old, "clearly sharper than before ({ours:.2} vs {old:.2})");
    }

    #[test]
    fn start_codes_are_removed() {
        assert_eq!(strip_start_code(&[0, 0, 0, 1, 0x67, 1]), &[0x67, 1]);
        assert_eq!(strip_start_code(&[0, 0, 1, 0x68]), &[0x68]);
        assert_eq!(strip_start_code(&[0x65, 9]), &[0x65, 9]);
    }
}
