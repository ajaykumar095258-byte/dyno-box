//! Dependency-free procedural media and spatial output primitives.
//! These generators render the numerical field; they are not semantic prompt-to-media models.
use crate::NumericField;
use std::collections::HashMap;

pub const MAX_IMAGE_EDGE: u32 = 1024;
pub const MAX_IMAGE_PIXELS: usize = 1_048_576;
pub const MAX_AUDIO_SAMPLE_RATE: u32 = 48_000;
pub const MAX_AUDIO_DURATION_MS: u32 = 30_000;
pub const MAX_VIDEO_FRAMES: usize = 60;
pub const MAX_VIDEO_EDGE: u32 = 256;
pub const MAX_MESH_SEGMENTS: u32 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationError {
    InvalidDimensions,
    OutputTooLarge,
    InvalidAudioSpec,
    InvalidVideoSpec,
    InvalidMeshSpec,
    Field,
    EncodingOverflow,
    InvalidTitle,
}
impl std::fmt::Display for GenerationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for GenerationError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedImage {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}
impl GeneratedImage {
    pub fn encode_bmp(&self) -> Result<Vec<u8>, GenerationError> {
        let row_bytes = (self.width as usize)
            .checked_mul(3)
            .ok_or(GenerationError::EncodingOverflow)?;
        let stride = row_bytes
            .checked_add(3)
            .ok_or(GenerationError::EncodingOverflow)?
            & !3;
        let pixel_bytes = stride
            .checked_mul(self.height as usize)
            .ok_or(GenerationError::EncodingOverflow)?;
        let file_size = 54usize
            .checked_add(pixel_bytes)
            .ok_or(GenerationError::EncodingOverflow)?;
        let file_size_u32 =
            u32::try_from(file_size).map_err(|_| GenerationError::EncodingOverflow)?;
        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&file_size_u32.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        out.extend_from_slice(&[0; 16]);
        let padding = stride - row_bytes;
        for y in (0..self.height as usize).rev() {
            for x in 0..self.width as usize {
                let index = (y * self.width as usize + x) * 3;
                out.extend_from_slice(&[self.rgb[index + 2], self.rgb[index + 1], self.rgb[index]]);
            }
            out.resize(out.len() + padding, 0);
        }
        Ok(out)
    }
}

pub fn render_image(
    field: &NumericField,
    width: u32,
    height: u32,
    phase: f64,
) -> Result<GeneratedImage, GenerationError> {
    validate_dimensions(width, height, MAX_IMAGE_EDGE, MAX_IMAGE_PIXELS)?;
    if !phase.is_finite() || !(0.0..=1.0).contains(&phase) {
        return Err(GenerationError::InvalidDimensions);
    }
    let count = (width as usize)
        .checked_mul(height as usize)
        .ok_or(GenerationError::OutputTooLarge)?;
    let mut rgb = Vec::with_capacity(count * 3);
    for y in 0..height {
        for x in 0..width {
            let point = [
                x as f64 / (width - 1).max(1) as f64,
                y as f64 / (height - 1).max(1) as f64,
                phase,
            ];
            let sample = field
                .sample_channels(point)
                .map_err(|_| GenerationError::Field)?;
            let c = sample.channels;
            let ridge = (c[3].potential.abs() * 0.22).clamp(0.0, 0.22);
            rgb.push(to_byte(
                (c[0].potential * 0.5 + 0.5 + ridge).clamp(0.0, 1.0),
            ));
            rgb.push(to_byte((c[1].potential * 0.5 + 0.5).clamp(0.0, 1.0)));
            rgb.push(to_byte(
                (c[2].potential * 0.5 + 0.5 - ridge * 0.5).clamp(0.0, 1.0),
            ));
        }
    }
    Ok(GeneratedImage { width, height, rgb })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioSpec {
    pub sample_rate: u32,
    pub duration_ms: u32,
    pub base_frequency_hz: f64,
    pub amplitude: f64,
}
impl AudioSpec {
    pub fn validate(self) -> Result<Self, GenerationError> {
        if !(8_000..=MAX_AUDIO_SAMPLE_RATE).contains(&self.sample_rate)
            || self.duration_ms == 0
            || self.duration_ms > MAX_AUDIO_DURATION_MS
            || !self.base_frequency_hz.is_finite()
            || !(20.0..=20_000.0).contains(&self.base_frequency_hz)
            || !self.amplitude.is_finite()
            || !(0.0..=1.0).contains(&self.amplitude)
        {
            return Err(GenerationError::InvalidAudioSpec);
        }
        Ok(self)
    }
}
pub fn render_wav(field: &NumericField, spec: AudioSpec) -> Result<Vec<u8>, GenerationError> {
    let spec = spec.validate()?;
    let count = (spec.sample_rate as u64)
        .checked_mul(spec.duration_ms as u64)
        .ok_or(GenerationError::OutputTooLarge)?
        / 1000;
    let data_bytes = count
        .checked_mul(2)
        .ok_or(GenerationError::OutputTooLarge)?;
    let data_len = u32::try_from(data_bytes).map_err(|_| GenerationError::OutputTooLarge)?;
    let mut pcm = Vec::with_capacity(data_bytes as usize);
    for index in 0..count {
        let t = index as f64 / spec.sample_rate as f64;
        let position = [
            (t * 0.17).fract(),
            (t * 0.11).fract(),
            (t / (spec.duration_ms as f64 / 1000.0)).clamp(0.0, 1.0),
        ];
        let sample = field
            .sample_channels(position)
            .map_err(|_| GenerationError::Field)?;
        let modulation = 1.0 + sample.channels[0].potential * 0.08;
        let harmonic = (std::f64::consts::TAU * spec.base_frequency_hz * modulation * t).sin()
            * 0.72
            + (std::f64::consts::TAU * spec.base_frequency_hz * 2.0 * t).sin() * 0.18
            + sample.channels[1].potential * 0.10;
        let envelope = (std::f64::consts::PI * (index as f64 / count.max(1) as f64))
            .sin()
            .abs()
            .min(1.0);
        let value = (harmonic * envelope * spec.amplitude).clamp(-1.0, 1.0);
        pcm.extend_from_slice(&((value * i16::MAX as f64) as i16).to_le_bytes());
    }
    let riff_size = 36u32
        .checked_add(data_len)
        .ok_or(GenerationError::EncodingOverflow)?;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&spec.sample_rate.to_le_bytes());
    out.extend_from_slice(&(spec.sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&pcm);
    Ok(out)
}

pub fn render_gif(
    field: &NumericField,
    width: u32,
    height: u32,
    frames: usize,
    fps: u8,
) -> Result<Vec<u8>, GenerationError> {
    validate_dimensions(
        width,
        height,
        MAX_VIDEO_EDGE,
        (MAX_VIDEO_EDGE * MAX_VIDEO_EDGE) as usize,
    )?;
    if !(2..=MAX_VIDEO_FRAMES).contains(&frames) || fps == 0 || fps > 30 {
        return Err(GenerationError::InvalidVideoSpec);
    }
    let mut images = Vec::with_capacity(frames);
    for frame in 0..frames {
        images.push(render_image(
            field,
            width,
            height,
            frame as f64 / (frames - 1) as f64,
        )?);
    }
    encode_gif_frames(&images, fps)
}

/// Encode same-sized RGB frames as a looping GIF89a animation.
pub fn encode_gif_frames(
    frames: &[GeneratedImage],
    fps: u8,
) -> Result<Vec<u8>, GenerationError> {
    if !(2..=MAX_VIDEO_FRAMES).contains(&frames.len()) || fps == 0 || fps > 30 {
        return Err(GenerationError::InvalidVideoSpec);
    }
    let width = frames[0].width;
    let height = frames[0].height;
    validate_dimensions(
        width,
        height,
        MAX_VIDEO_EDGE,
        (MAX_VIDEO_EDGE * MAX_VIDEO_EDGE) as usize,
    )?;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .ok_or(GenerationError::OutputTooLarge)?;
    if frames.iter().any(|frame| {
        frame.width != width || frame.height != height || frame.rgb.len() != expected
    }) {
        return Err(GenerationError::InvalidVideoSpec);
    }

    let mut out = Vec::new();
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&(width as u16).to_le_bytes());
    out.extend_from_slice(&(height as u16).to_le_bytes());
    out.extend_from_slice(&[0xF7, 0, 0]);
    for index in 0..256u16 {
        let r = ((index >> 5) & 7) * 255 / 7;
        let g = ((index >> 2) & 7) * 255 / 7;
        let b = (index & 3) * 255 / 3;
        out.extend_from_slice(&[r as u8, g as u8, b as u8]);
    }
    out.extend_from_slice(&[0x21, 0xFF, 0x0B]);
    out.extend_from_slice(b"NETSCAPE2.0");
    out.extend_from_slice(&[3, 1, 0, 0, 0]);
    let delay = (100u16 / fps as u16).max(1);
    for frame in frames {
        out.extend_from_slice(&[0x21, 0xF9, 4, 0]);
        out.extend_from_slice(&delay.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.push(0x2C);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(width as u16).to_le_bytes());
        out.extend_from_slice(&(height as u16).to_le_bytes());
        out.push(0);
        out.push(8);
        let indexed: Vec<u8> = frame
            .rgb
            .chunks_exact(3)
            .map(|pixel| {
                (pixel[0] & 0xE0) | ((pixel[1] & 0xE0) >> 3) | (pixel[2] >> 6)
            })
            .collect();
        let compressed = gif_lzw(&indexed);
        for chunk in compressed.chunks(255) {
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
        out.push(0);
    }
    out.push(0x3B);
    Ok(out)
}

pub fn generate_obj_heightfield(
    field: &NumericField,
    segments_x: u32,
    segments_z: u32,
    height_scale: f64,
) -> Result<String, GenerationError> {
    if segments_x == 0
        || segments_z == 0
        || segments_x > MAX_MESH_SEGMENTS
        || segments_z > MAX_MESH_SEGMENTS
        || !height_scale.is_finite()
        || !(0.0..=100.0).contains(&height_scale)
    {
        return Err(GenerationError::InvalidMeshSpec);
    }
    let vertices = (segments_x as usize + 1)
        .checked_mul(segments_z as usize + 1)
        .ok_or(GenerationError::OutputTooLarge)?;
    if vertices > 20_000 {
        return Err(GenerationError::OutputTooLarge);
    }
    let mut out = String::with_capacity(vertices * 48);
    out.push_str("# DYNO BOX procedural numerical-field mesh\n");
    for z in 0..=segments_z {
        for x in 0..=segments_x {
            let px = x as f64 / segments_x as f64;
            let pz = z as f64 / segments_z as f64;
            let sample = field
                .sample([px, 0.5, pz])
                .map_err(|_| GenerationError::Field)?;
            let y = sample.potential * height_scale;
            out.push_str(&format!("v {px:.6} {y:.6} {pz:.6}\n"));
        }
    }
    for z in 0..segments_z {
        for x in 0..segments_x {
            let a = z * (segments_x + 1) + x + 1;
            let b = a + 1;
            let c = a + segments_x + 1;
            let d = c + 1;
            out.push_str(&format!("f {a} {c} {b}\nf {b} {c} {d}\n"));
        }
    }
    Ok(out)
}

pub fn generate_html_app(title: &str, description: &str) -> Result<String, GenerationError> {
    if title.trim().is_empty()
        || title.len() > 120
        || description.len() > 1_000
        || title.chars().any(char::is_control)
    {
        return Err(GenerationError::InvalidTitle);
    }
    let title = escape_html(title);
    let description = escape_html(description);
    Ok(format!("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{title}</title>\n<style>body{{font:16px system-ui;margin:0;min-height:100vh;display:grid;place-items:center;background:#10131b;color:#eef}}main{{max-width:48rem;padding:3rem}}p{{color:#aab}}</style>\n</head>\n<body><main><h1>{title}</h1><p>{description}</p></main></body>\n</html>\n"))
}
fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn validate_dimensions(
    width: u32,
    height: u32,
    max_edge: u32,
    max_pixels: usize,
) -> Result<(), GenerationError> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(GenerationError::OutputTooLarge)?;
    if width == 0 || height == 0 || width > max_edge || height > max_edge {
        return Err(GenerationError::InvalidDimensions);
    }
    if pixels > max_pixels {
        return Err(GenerationError::OutputTooLarge);
    }
    Ok(())
}
fn to_byte(value: f64) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

fn gif_lzw(data: &[u8]) -> Vec<u8> {
    const CLEAR: u16 = 256;
    const END: u16 = 257;
    let mut writer = BitWriter::default();
    let mut dictionary: HashMap<(u16, u8), u16> = HashMap::new();
    let mut code_size = 9u8;
    let mut next_code = 258u16;
    writer.write(CLEAR, code_size);
    let Some((&first, rest)) = data.split_first() else {
        writer.write(END, code_size);
        return writer.finish();
    };
    let mut prefix = first as u16;
    for &byte in rest {
        if let Some(&code) = dictionary.get(&(prefix, byte)) {
            prefix = code;
        } else {
            writer.write(prefix, code_size);
            if next_code < 4096 {
                dictionary.insert((prefix, byte), next_code);
                next_code += 1;
                if next_code == (1u16 << code_size) && code_size < 12 {
                    code_size += 1;
                }
            } else {
                writer.write(CLEAR, code_size);
                dictionary.clear();
                code_size = 9;
                next_code = 258;
            }
            prefix = byte as u16;
        }
    }
    writer.write(prefix, code_size);
    writer.write(END, code_size);
    writer.finish()
}
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    accumulator: u32,
    bits: u8,
}
impl BitWriter {
    fn write(&mut self, code: u16, size: u8) {
        self.accumulator |= (code as u32) << self.bits;
        self.bits += size;
        while self.bits >= 8 {
            self.bytes.push(self.accumulator as u8);
            self.accumulator >>= 8;
            self.bits -= 8;
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push(self.accumulator as u8);
        }
        self.bytes
    }
}
