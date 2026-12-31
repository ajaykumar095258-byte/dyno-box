//! Prompt-guided procedural image composition built only from DYNO's numeric field.
//! This is a deterministic scene grammar and rasterizer, not a learned diffusion model.
use crate::{GeneratedImage, GenerationError, NumericField, MAX_IMAGE_EDGE, MAX_IMAGE_PIXELS};

pub const MAX_IMAGE_PROMPT_BYTES: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageScene {
    Landscape,
    Sunset,
    Night,
    Forest,
    House,
    Lake,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageStyle {
    Natural,
    Dreamlike,
    Minimal,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImagePromptError {
    EmptyPrompt,
    PromptTooLong,
    UnsupportedPrompt,
    InvalidDimensions,
    Field,
    Quality,
}
impl std::fmt::Display for ImagePromptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ImagePromptError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageGenerationReport {
    pub scene: ImageScene,
    pub style: ImageStyle,
    pub detected_elements: Vec<&'static str>,
    pub prompt_seed: u64,
    pub image: GeneratedImage,
}
impl ImageGenerationReport {
    pub fn encode_bmp(&self) -> Result<Vec<u8>, GenerationError> {
        self.image.encode_bmp()
    }
}

#[derive(Debug, Clone, Copy)]
struct Palette {
    top: [u8; 3],
    horizon: [u8; 3],
    ground: [u8; 3],
    mountain_back: [u8; 3],
    mountain_front: [u8; 3],
    water: [u8; 3],
    accent: [u8; 3],
    foliage: [u8; 3],
}
pub fn generate_image_from_prompt(
    field: &NumericField,
    prompt: &str,
    width: u32,
    height: u32,
) -> Result<ImageGenerationReport, ImagePromptError> {
    if prompt.trim().is_empty() {
        return Err(ImagePromptError::EmptyPrompt);
    }
    if prompt.len() > MAX_IMAGE_PROMPT_BYTES {
        return Err(ImagePromptError::PromptTooLong);
    }
    if width == 0
        || height == 0
        || width > MAX_IMAGE_EDGE
        || height > MAX_IMAGE_EDGE
        || (width as usize)
            .checked_mul(height as usize)
            .map_or(true, |n| n > MAX_IMAGE_PIXELS)
    {
        return Err(ImagePromptError::InvalidDimensions);
    }
    let p = prompt.to_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|term| p.contains(term));
    let night = has(&["night", "moon", "stars", "रात", "चाँद", "चांद", "तारे"]);
    let sunset = has(&[
        "sunset",
        "sunrise",
        "evening",
        "sun",
        "सूर्यास्त",
        "सूरज",
        "शाम",
        "सुबह",
    ]);
    let forest = has(&["forest", "woods", "tree", "trees", "जंगल", "पेड़", "पेड़", "वन"]);
    let house = has(&["house", "home", "cabin", "घर", "मकान"]);
    let lake = has(&[
        "lake",
        "river",
        "ocean",
        "sea",
        "water",
        "झील",
        "नदी",
        "समुद्र",
        "पानी",
    ]);
    let mountain = has(&["mountain", "hill", "पहाड़", "पहाड़", "पर्वत"]);
    let scene = if night {
        ImageScene::Night
    } else if sunset {
        ImageScene::Sunset
    } else if forest {
        ImageScene::Forest
    } else if house {
        ImageScene::House
    } else if lake {
        ImageScene::Lake
    } else if mountain {
        ImageScene::Landscape
    } else {
        return Err(ImagePromptError::UnsupportedPrompt);
    };
    let dream = has(&["dream", "fantasy", "magical", "surreal", "जादुई", "सपना"]);
    let minimal = has(&["minimal", "simple", "minimalist", "सरल"]);
    let style = if dream {
        ImageStyle::Dreamlike
    } else if minimal {
        ImageStyle::Minimal
    } else {
        ImageStyle::Natural
    };
    let mut elements = vec!["sky"];
    if night {
        elements.extend(["moon", "stars"]);
    } else {
        elements.push("sun");
    }
    if mountain || scene == ImageScene::Landscape || scene == ImageScene::Sunset {
        elements.push("mountains");
    }
    if lake || scene == ImageScene::Lake {
        elements.push("water");
    }
    if forest {
        elements.push("trees");
    }
    if house {
        elements.push("house");
    }
    if !forest && !house && !lake {
        elements.push("ground");
    }
    let seed = prompt.bytes().fold(0xD1_0B_0A_01u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    let palette = palette_for(scene, style);
    let mut rgb = vec![0u8; width as usize * height as usize * 3];
    let horizon = (height as f64 * if lake { 0.57 } else { 0.62 }) as i32;
    for y in 0..height as i32 {
        let t = y as f64 / (height.saturating_sub(1).max(1)) as f64;
        let base = mix(palette.top, palette.horizon, smooth(t.min(1.0)));
        for x in 0..width as i32 {
            let nx = x as f64 / width.max(1) as f64;
            let grain = if style == ImageStyle::Minimal {
                0.0
            } else {
                field
                    .sample([nx, t, ((seed >> 16) as f64 / u64::MAX as f64)])
                    .map_err(|_| ImagePromptError::Field)?
                    .potential
                    * 3.0
            };
            let color = offset(base, grain);
            put(&mut rgb, width, height, x, y, color);
        }
    }
    let sun_x = (width as f64 * if night { 0.72 } else { 0.73 }) as i32;
    let sun_y = (height as f64
        * if night {
            0.22
        } else if sunset {
            0.36
        } else {
            0.24
        }) as i32;
    let radius = (width.min(height) as f64
        * if style == ImageStyle::Minimal {
            0.075
        } else {
            0.09
        }) as i32;
    circle(
        &mut rgb,
        width,
        height,
        sun_x,
        sun_y,
        radius
            + if style == ImageStyle::Dreamlike {
                radius / 2
            } else {
                0
            },
        if night {
            [95, 139, 220]
        } else {
            palette.accent
        },
    );
    circle(
        &mut rgb,
        width,
        height,
        sun_x,
        sun_y,
        radius,
        if night {
            [226, 235, 255]
        } else {
            [255, 226, 150]
        },
    );
    if night {
        for i in 0..48u64 {
            let h = mix_hash(seed.wrapping_add(i.wrapping_mul(0x9E3779B97F4A7C15)));
            let x = (h % width.max(1) as u64) as i32;
            let y = ((h >> 24) % (height.max(1) as u64 * 42 / 100).max(1)) as i32;
            put(&mut rgb, width, height, x, y, [235, 241, 255]);
        }
    } else {
        for i in 0..3 {
            let cx = (width as f64 * (0.18 + i as f64 * 0.22)) as i32;
            let cy = (height as f64 * (0.19 + (i % 2) as f64 * 0.06)) as i32;
            ellipse(
                &mut rgb,
                width,
                height,
                cx,
                cy,
                (width / 15).max(5) as i32,
                (height / 45).max(3) as i32,
                if style == ImageStyle::Dreamlike {
                    [255, 205, 222]
                } else {
                    [235, 239, 245]
                },
            );
        }
    }
    if mountain || scene == ImageScene::Landscape || scene == ImageScene::Sunset || forest {
        mountain_shape(
            &mut rgb,
            width,
            height,
            horizon,
            palette.mountain_back,
            seed,
            0.0,
        );
        mountain_shape(
            &mut rgb,
            width,
            height,
            horizon + height as i32 / 12,
            palette.mountain_front,
            seed ^ 0xA5A5A5A5,
            1.0,
        );
    }
    if lake {
        rect(
            &mut rgb,
            width,
            height,
            0,
            horizon,
            width as i32,
            height as i32,
            palette.water,
        );
        for row in 0..(height as i32 - horizon).max(0) {
            let y = horizon + row;
            let wave = (row as f64 * 0.23).sin() * (width as f64 * 0.018);
            let start = (width as f64 * 0.5 + wave) as i32;
            let len = (width as f64 * (0.08 + ((row * 13 % 17) as f64 / 170.0))) as i32;
            rect(
                &mut rgb,
                width,
                height,
                start,
                y,
                len,
                1,
                if night {
                    [140, 165, 210]
                } else {
                    [185, 218, 220]
                },
            );
        }
    } else {
        rect(
            &mut rgb,
            width,
            height,
            0,
            horizon,
            width as i32,
            height as i32,
            palette.ground,
        );
    }
    if forest {
        for i in 0..7 {
            let x = (width as i32 * (i + 1)) / 8;
            let base = height as i32 - (height as i32 * (i % 3 + 2)) / 12;
            tree(
                &mut rgb,
                width,
                height,
                x,
                base,
                (width.min(height) as i32 / 9).max(8),
                palette.foliage,
            );
        }
    }
    if house {
        let hx = (width as f64 * 0.36) as i32;
        let hy = (height as f64 * 0.55) as i32;
        let hw = (width as i32 / 4).max(16);
        let hh = (height as i32 / 4).max(16);
        rect(&mut rgb, width, height, hx, hy, hw, hh, [224, 190, 143]);
        triangle(
            &mut rgb,
            width,
            height,
            (hx - 8, hy + 2),
            (hx + hw / 2, hy - hh / 2),
            (hx + hw + 8, hy + 2),
            [117, 65, 65],
        );
        rect(
            &mut rgb,
            width,
            height,
            hx + hw / 2 - hw / 10,
            hy + hh / 2,
            (hw / 5).max(3),
            hh / 2,
            [70, 83, 108],
        );
        rect(
            &mut rgb,
            width,
            height,
            hx + hw / 8,
            hy + hh / 4,
            (hw / 5).max(3),
            (hh / 4).max(3),
            [139, 205, 225],
        );
        rect(
            &mut rgb,
            width,
            height,
            hx + hw * 3 / 4,
            hy + hh / 4,
            (hw / 5).max(3),
            (hh / 4).max(3),
            [139, 205, 225],
        );
    }
    if scene == ImageScene::Sunset {
        circle(
            &mut rgb,
            width,
            height,
            sun_x,
            sun_y,
            radius,
            [255, 185, 112],
        );
    }
    let mut image = GeneratedImage { width, height, rgb };
    crate::finish_image(&mut image, crate::ImageQuality::default())
        .map_err(|_| ImagePromptError::Quality)?;
    Ok(ImageGenerationReport {
        scene,
        style,
        detected_elements: elements,
        prompt_seed: seed,
        image,
    })
}
fn palette_for(scene: ImageScene, style: ImageStyle) -> Palette {
    if style == ImageStyle::Dreamlike {
        return Palette {
            top: [42, 32, 92],
            horizon: [224, 120, 166],
            ground: [65, 92, 119],
            mountain_back: [111, 103, 176],
            mountain_front: [65, 66, 125],
            water: [57, 78, 133],
            accent: [255, 190, 232],
            foliage: [57, 139, 128],
        };
    }
    if scene == ImageScene::Night {
        return Palette {
            top: [8, 16, 42],
            horizon: [42, 58, 92],
            ground: [20, 43, 48],
            mountain_back: [49, 65, 91],
            mountain_front: [29, 44, 68],
            water: [18, 39, 68],
            accent: [130, 165, 230],
            foliage: [24, 75, 56],
        };
    }
    if scene == ImageScene::Sunset {
        return Palette {
            top: [67, 74, 132],
            horizon: [245, 137, 105],
            ground: [57, 83, 63],
            mountain_back: [103, 91, 125],
            mountain_front: [57, 66, 91],
            water: [58, 103, 125],
            accent: [255, 180, 110],
            foliage: [35, 102, 64],
        };
    }
    Palette {
        top: [62, 145, 210],
        horizon: [190, 220, 231],
        ground: [77, 119, 69],
        mountain_back: [121, 151, 164],
        mountain_front: [73, 104, 111],
        water: [59, 131, 159],
        accent: [255, 216, 124],
        foliage: [35, 105, 57],
    }
}
fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f64 * (1.0 - t) + b[i] as f64 * t).round() as u8)
}
fn offset(c: [u8; 3], v: f64) -> [u8; 3] {
    c.map(|x| (x as f64 + v).clamp(0.0, 255.0) as u8)
}
fn put(rgb: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3]) {
    if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
        let i = (y as usize * w as usize + x as usize) * 3;
        rgb[i..i + 3].copy_from_slice(&c);
    }
}
#[allow(clippy::too_many_arguments)]
fn rect(rgb: &mut [u8], w: u32, h: u32, x: i32, y: i32, rw: i32, rh: i32, c: [u8; 3]) {
    for py in y.max(0)..(y + rh).min(h as i32) {
        for px in x.max(0)..(x + rw).min(w as i32) {
            put(rgb, w, h, px, py, c);
        }
    }
}
fn circle(rgb: &mut [u8], w: u32, h: u32, cx: i32, cy: i32, r: i32, c: [u8; 3]) {
    for y in (cy - r).max(0)..=(cy + r).min(h as i32 - 1) {
        for x in (cx - r).max(0)..=(cx + r).min(w as i32 - 1) {
            if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r {
                put(rgb, w, h, x, y, c);
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn ellipse(rgb: &mut [u8], w: u32, h: u32, cx: i32, cy: i32, rx: i32, ry: i32, c: [u8; 3]) {
    for y in (cy - ry).max(0)..=(cy + ry).min(h as i32 - 1) {
        for x in (cx - rx).max(0)..=(cx + rx).min(w as i32 - 1) {
            if ((x - cx) * (x - cx)) as f64 / (rx * rx).max(1) as f64
                + ((y - cy) * (y - cy)) as f64 / (ry * ry).max(1) as f64
                <= 1.0
            {
                put(rgb, w, h, x, y, c);
            }
        }
    }
}
fn triangle(
    rgb: &mut [u8],
    w: u32,
    h: u32,
    a: (i32, i32),
    b: (i32, i32),
    c: (i32, i32),
    color: [u8; 3],
) {
    let min_x = a.0.min(b.0).min(c.0).max(0);
    let max_x = a.0.max(b.0).max(c.0).min(w as i32 - 1);
    let min_y = a.1.min(b.1).min(c.1).max(0);
    let max_y = a.1.max(b.1).max(c.1).min(h as i32 - 1);
    let edge = |p: (i32, i32), q: (i32, i32), x: i32, y: i32| {
        (x - p.0) * (q.1 - p.1) - (y - p.1) * (q.0 - p.0)
    };
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d1 = edge(a, b, x, y);
            let d2 = edge(b, c, x, y);
            let d3 = edge(c, a, x, y);
            if (d1 >= 0 && d2 >= 0 && d3 >= 0) || (d1 <= 0 && d2 <= 0 && d3 <= 0) {
                put(rgb, w, h, x, y, color);
            }
        }
    }
}
fn mountain_shape(
    rgb: &mut [u8],
    w: u32,
    h: u32,
    base: i32,
    color: [u8; 3],
    seed: u64,
    offset_y: f64,
) {
    let peaks = [0.0, 0.22, 0.49, 0.74, 1.0];
    let heights = [0.20, 0.42, 0.24, 0.38, 0.18];
    for x in 0..w as i32 {
        let t = x as f64 / w.max(1) as f64;
        let seg = (t * 4.0).floor().min(3.0) as usize;
        let local = t * 4.0 - seg as f64;
        let shape = heights[seg] * (1.0 - local) + heights[seg + 1] * local;
        let jitter = (mix_hash(seed.wrapping_add(x as u64)) % 13) as f64 / 1000.0;
        let y = base - ((shape + jitter + offset_y * 0.02) * h as f64) as i32;
        rect(rgb, w, h, x, y, 1, h as i32 - y, color);
    }
    let _ = peaks;
}
fn tree(rgb: &mut [u8], w: u32, h: u32, x: i32, base: i32, size: i32, color: [u8; 3]) {
    rect(
        rgb,
        w,
        h,
        x - size / 12,
        base - size / 3,
        size / 6,
        size / 3,
        [91, 65, 48],
    );
    triangle(
        rgb,
        w,
        h,
        (x - size / 2, base - size / 3),
        (x, base - size),
        (x + size / 2, base - size / 3),
        color,
    );
    triangle(
        rgb,
        w,
        h,
        (x - size * 2 / 5, base - size / 2),
        (x, base - size * 5 / 4),
        (x + size * 2 / 5, base - size / 2),
        offset(color, 15.0),
    );
}
fn mix_hash(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
