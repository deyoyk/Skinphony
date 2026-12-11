use std::{
    io::Cursor,
    sync::{Arc, LazyLock},
};

use image::{
    ImageFormat, ImageReader, Limits, Rgba, RgbaImage,
    imageops::{self, FilterType},
};

const SKIN_SIZE: u32 = 64;
const LEGACY_HEIGHT: u32 = 32;
const CAPE_WIDTH: u32 = 64;
const CAPE_HEIGHT: u32 = 32;
const MAX_SOURCE_DIMENSION: u32 = 2048;
const MAX_TEXTURE_BYTES: usize = 2 * 1024 * 1024;
const MAX_DECODE_ALLOC: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct SkinTexture {
    pub image: RgbaImage,
    pub hash: String,
}

#[derive(Clone, Debug)]
pub struct CapeTexture {
    pub image: RgbaImage,
    pub hash: String,
}

#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error("texture is too large")]
    TooLarge,
    #[error("image could not be decoded: {0}")]
    Decode(String),
    #[error("unsupported skin dimensions {0}x{1}")]
    Dimensions(u32, u32),
    #[error("unsupported cape dimensions {0}x{1}")]
    CapeDimensions(u32, u32),
}

impl SkinTexture {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TextureError> {
        let rgba = decode_texture(bytes)?;
        let (width, height) = rgba.dimensions();

        if width < SKIN_SIZE || height < LEGACY_HEIGHT {
            return Err(TextureError::Dimensions(width, height));
        }

        let image = if width == height {
            rgba
        } else if width == height * 2 {
            let legacy = resize(&rgba, SKIN_SIZE, LEGACY_HEIGHT);
            upgrade_legacy(legacy)
        } else {
            return Err(TextureError::Dimensions(width, height));
        };

        Ok(Self {
            image,
            hash: hash(bytes),
        })
    }
}

impl CapeTexture {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TextureError> {
        let rgba = decode_texture(bytes)?;
        let (width, height) = rgba.dimensions();

        if width < CAPE_WIDTH || height < CAPE_HEIGHT || width != height * 2 {
            return Err(TextureError::CapeDimensions(width, height));
        }

        Ok(Self {
            image: rgba,
            hash: hash(bytes),
        })
    }
}

fn decode_texture(bytes: &[u8]) -> Result<RgbaImage, TextureError> {
    if bytes.is_empty() || bytes.len() > MAX_TEXTURE_BYTES {
        return Err(TextureError::TooLarge);
    }

    let mut reader = ImageReader::new(Cursor::new(bytes));
    reader.set_format(ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_DIMENSION);
    limits.max_image_height = Some(MAX_SOURCE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    reader
        .decode()
        .map(|image| image.to_rgba8())
        .map_err(|error| TextureError::Decode(error.to_string()))
}

fn resize(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if image.dimensions() == (width, height) {
        return image.clone();
    }
    imageops::resize(image, width, height, FilterType::Nearest)
}

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn upgrade_legacy(source: RgbaImage) -> RgbaImage {
    let mut image = RgbaImage::new(SKIN_SIZE, SKIN_SIZE);
    imageops::replace(&mut image, &source, 0, 0);

    copy_rect(&mut image, (24, 48), (20, 52), (4, 16), (8, 20));
    copy_rect(&mut image, (28, 48), (24, 52), (8, 16), (12, 20));
    copy_rect(&mut image, (20, 52), (16, 64), (8, 20), (12, 32));
    copy_rect(&mut image, (24, 52), (20, 64), (4, 20), (8, 32));
    copy_rect(&mut image, (28, 52), (24, 64), (0, 20), (4, 32));
    copy_rect(&mut image, (32, 52), (28, 64), (12, 20), (16, 32));
    copy_rect(&mut image, (40, 48), (36, 52), (44, 16), (48, 20));
    copy_rect(&mut image, (44, 48), (40, 52), (48, 16), (52, 20));
    copy_rect(&mut image, (36, 52), (32, 64), (48, 20), (52, 32));
    copy_rect(&mut image, (40, 52), (36, 64), (44, 20), (48, 32));
    copy_rect(&mut image, (44, 52), (40, 64), (40, 20), (44, 32));
    copy_rect(&mut image, (48, 52), (44, 64), (52, 20), (56, 32));

    clear_area(&mut image, 32, 0, 64, 16);

    image
}

fn copy_rect(
    image: &mut RgbaImage,
    destination_start: (u32, u32),
    destination_end: (u32, u32),
    source_start: (u32, u32),
    source_end: (u32, u32),
) {
    let dy = range(destination_start.1, destination_end.1);
    let dx = range(destination_start.0, destination_end.0);
    let sy = range(source_start.1, source_end.1);
    let sx = range(source_start.0, source_end.0);

    for (destination_y, source_y) in dy.into_iter().zip(sy) {
        for (destination_x, source_x) in dx.iter().copied().zip(sx.iter().copied()) {
            if let Some(pixel) = image.get_pixel_checked(source_x, source_y).copied() {
                image.put_pixel(destination_x, destination_y, pixel);
            }
        }
    }
}

fn range(start: u32, end: u32) -> Vec<u32> {
    if start < end {
        (start..end).collect()
    } else {
        (end..start).rev().collect()
    }
}

fn clear_area(image: &mut RgbaImage, x1: u32, y1: u32, x2: u32, y2: u32) {
    let min_x = x1.min(x2);
    let max_x = x1.max(x2);
    let min_y = y1.min(y2);
    let max_y = y1.max(y2);

    for y in min_y..max_y {
        for x in min_x..max_x {
            if let Some(pixel) = image.get_pixel_mut_checked(x, y) {
                *pixel = Rgba([pixel[0], pixel[1], pixel[2], 0]);
            }
        }
    }
}

pub static STEVE: LazyLock<Arc<SkinTexture>> = LazyLock::new(|| {
    Arc::new(
        SkinTexture::from_bytes(include_bytes!("../../assets/steve.png"))
            .expect("embedded steve skin must be valid"),
    )
});

pub static ALEX: LazyLock<Arc<SkinTexture>> = LazyLock::new(|| {
    Arc::new(
        SkinTexture::from_bytes(include_bytes!("../../assets/alex.png"))
            .expect("embedded alex skin must be valid"),
    )
});

pub static SHADOW_RECTANGLE: LazyLock<RgbaImage> = LazyLock::new(|| {
    image::load_from_memory(include_bytes!("../../assets/shadow_rectangle.png"))
        .expect("embedded shadow rectangle must be valid")
        .to_rgba8()
});

pub static SHADOW_SQUARE: LazyLock<RgbaImage> = LazyLock::new(|| {
    image::load_from_memory(include_bytes!("../../assets/shadow_square.png"))
        .expect("embedded shadow square must be valid")
        .to_rgba8()
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::encode_png;

    #[test]
    fn embedded_skins_are_valid() {
        assert_eq!(STEVE.image.dimensions(), (64, 64));
        assert_eq!(ALEX.image.dimensions(), (64, 64));
    }

    #[test]
    fn rejects_non_png() {
        assert!(SkinTexture::from_bytes(b"not a png").is_err());
    }

    #[test]
    fn rejects_small_images() {
        let image = RgbaImage::new(16, 16);
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        assert!(SkinTexture::from_bytes(&bytes).is_err());
    }

    #[test]
    fn upgrades_legacy_skins() {
        let source = image::load_from_memory(include_bytes!("../../assets/steve.png"))
            .unwrap()
            .to_rgba8();
        let legacy = imageops::crop_imm(&source, 0, 0, 64, 32).to_image();
        let bytes = encode_png(&legacy).unwrap();
        let texture = SkinTexture::from_bytes(&bytes).unwrap();
        assert_eq!(texture.image.dimensions(), (64, 64));
        for (x, y) in [(36, 52), (44, 20), (20, 52), (4, 20)] {
            assert!(
                texture
                    .image
                    .get_pixel(x, y)
                    .0
                    .iter()
                    .any(|channel| *channel > 0)
            );
        }
        assert_eq!(texture.image.get_pixel(40, 8)[3], 0);
    }

    #[test]
    fn preserves_hd_skins() {
        let source = image::load_from_memory(include_bytes!("../../assets/steve.png"))
            .unwrap()
            .to_rgba8();
        let hd = imageops::resize(&source, 128, 128, FilterType::Nearest);
        let bytes = encode_png(&hd).unwrap();
        let texture = SkinTexture::from_bytes(&bytes).unwrap();
        assert_eq!(texture.image.dimensions(), (128, 128));
    }

    #[test]
    fn accepts_capes() {
        let cape = RgbaImage::from_pixel(64, 32, Rgba([10, 20, 30, 255]));
        let bytes = encode_png(&cape).unwrap();
        let texture = CapeTexture::from_bytes(&bytes).unwrap();
        assert_eq!(texture.image.dimensions(), (64, 32));
    }

    #[test]
    fn rejects_bad_cape_aspect() {
        let cape = RgbaImage::from_pixel(64, 64, Rgba([10, 20, 30, 255]));
        let bytes = encode_png(&cape).unwrap();
        assert!(CapeTexture::from_bytes(&bytes).is_err());
    }
}
