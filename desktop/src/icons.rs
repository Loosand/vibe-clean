use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct IconBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct IconAtlas {
    assets_dir: PathBuf,
    raw_cache: HashMap<String, Option<IconBitmap>>,
    scaled_cache: HashMap<(String, u32), IconBitmap>,
}

impl IconAtlas {
    pub fn new() -> Self {
        let mut candidates = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                // Inside .app/Contents/Resources/icons
                candidates.push(dir.join("../Resources/icons"));
                // target/debug or target/release -> ../../assets/icons
                candidates.push(dir.join("../../../assets/icons"));
                candidates.push(dir.join("../../assets/icons"));
            }
        }
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/icons"));
        candidates.push(PathBuf::from("/Volumes/ssd/vibeclean/assets/icons"));

        let assets_dir = candidates
            .into_iter()
            .find(|p| p.is_dir())
            .unwrap_or_else(|| PathBuf::from("../assets/icons"));

        Self {
            assets_dir,
            raw_cache: HashMap::new(),
            scaled_cache: HashMap::new(),
        }
    }

    /// Returns a crisp, box-filtered square RGBA bitmap at `target_px` × `target_px` physical pixels.
    pub fn get_sized(&mut self, id: &str, target_px: u32) -> Option<&IconBitmap> {
        let key = id.strip_prefix("auto-").unwrap_or(id).to_string();
        let target_px = target_px.clamp(16, 256);

        if !self.raw_cache.contains_key(&key) {
            let loaded = self
                .load_png(&self.assets_dir.join(format!("{key}.png")))
                .or_else(|| self.load_png(&self.assets_dir.join("agents-shared.png")));
            self.raw_cache.insert(key.clone(), loaded);
        }

        let cache_key = (key.clone(), target_px);
        if !self.scaled_cache.contains_key(&cache_key) {
            let raw = self.raw_cache.get(&key)?.as_ref()?;
            let bmp = if raw.width == target_px && raw.height == target_px {
                raw.clone()
            } else {
                downsample_rgba(raw, target_px, target_px)
            };
            self.scaled_cache.insert(cache_key.clone(), bmp);
        }
        self.scaled_cache.get(&cache_key)
    }

    fn load_png(&self, path: &Path) -> Option<IconBitmap> {
        let file = File::open(path).ok()?;
        let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
        decoder
            .set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        let bytes = &buf[..info.buffer_size()];

        let rgba = match info.color_type {
            png::ColorType::Rgba => bytes.to_vec(),
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for px in bytes.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for px in bytes.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for &g in bytes {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            _ => return None,
        };

        Some(IconBitmap {
            width: info.width,
            height: info.height,
            rgba,
        })
    }
}

/// Premultiplied area-average downsampler for crisp Retina icons without nearest-neighbor aliasing.
fn downsample_rgba(src: &IconBitmap, dst_w: u32, dst_h: u32) -> IconBitmap {
    let sw = src.width as f32;
    let sh = src.height as f32;
    let dw = dst_w as f32;
    let dh = dst_h as f32;
    let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];

    for y in 0..dst_h {
        let sy0 = (y as f32 * sh / dh).floor() as u32;
        let sy1 = (((y + 1) as f32 * sh / dh).ceil() as u32).clamp(sy0 + 1, src.height);
        for x in 0..dst_w {
            let sx0 = (x as f32 * sw / dw).floor() as u32;
            let sx1 = (((x + 1) as f32 * sw / dw).ceil() as u32).clamp(sx0 + 1, src.width);

            let (mut r_acc, mut g_acc, mut b_acc, mut a_acc) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let mut count = 0.0f32;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let idx = ((sy * src.width + sx) * 4) as usize;
                    let a = src.rgba[idx + 3] as f32 / 255.0;
                    r_acc += src.rgba[idx] as f32 * a;
                    g_acc += src.rgba[idx + 1] as f32 * a;
                    b_acc += src.rgba[idx + 2] as f32 * a;
                    a_acc += a;
                    count += 1.0;
                }
            }
            let dst_idx = ((y * dst_w + x) * 4) as usize;
            if a_acc > 1e-4 && count > 0.0 {
                out[dst_idx] = (r_acc / a_acc).clamp(0.0, 255.0).round() as u8;
                out[dst_idx + 1] = (g_acc / a_acc).clamp(0.0, 255.0).round() as u8;
                out[dst_idx + 2] = (b_acc / a_acc).clamp(0.0, 255.0).round() as u8;
                out[dst_idx + 3] = ((a_acc / count) * 255.0).clamp(0.0, 255.0).round() as u8;
            }
        }
    }

    IconBitmap {
        width: dst_w,
        height: dst_h,
        rgba: out,
    }
}
