//! Skin and cape images: checks, clean-up and identity.
//!
//! The same skin reaches the launcher as different files: the one the player picked, the one TakumiWeb re-encoded and
//! the one Minecraft serves. Every image goes through [`Texture::read`], which applies the clean-up Minecraft itself
//! does (the same one as `takumi-webpage/src/lib/server/skin-image.ts`) and identifies it by its visible pixels, so
//! the launcher can tell that two accounts wear the same skin.

use anyhow::{bail, Context};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Same limit as the website.
pub const MAX_BYTES: usize = 256 * 1024;
const DATA_URL: &str = "data:image/png;base64,";
const SIDE: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skin,
    Cape,
}

impl Kind {
    fn accepts(self, width: u32, height: u32) -> bool {
        match self {
            Kind::Skin => width == 64 && (height == 64 || height == 32),
            Kind::Cape => [64, 128, 256, 512].contains(&width) && height * 2 == width,
        }
    }

    fn size_error(self) -> &'static str {
        match self {
            Kind::Skin => types::t!(
                "Una skin tiene que medir 64×64 píxeles (o 64×32, formato antiguo).",
                "A skin must be 64×64 pixels (or 64×32, the old format)."
            ),
            Kind::Cape => types::t!(
                "Una capa tiene que medir 64×32 píxeles o un múltiplo (128×64, 256×128 o 512×256).",
                "A cape must be 64×32 pixels or a multiple (128×64, 256×128 or 512×256)."
            ),
        }
    }
}

/// A checked image, always 8-bit RGBA (and 64×64 for skins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    /// SHA-256 of the visible pixels, in hexadecimal.
    pub id: String,
    pub png: Vec<u8>,
    /// The skin is drawn for thin arms (Alex).
    pub slim: bool,
}

/// An image for the UI. As a `data:` URL, so the page's CSP needs no new host.
#[derive(Debug, Clone, Serialize)]
pub struct Image {
    pub id: String,
    pub image: String,
}

impl Texture {
    pub fn read(kind: Kind, bytes: &[u8]) -> anyhow::Result<Self> {
        if bytes.len() > MAX_BYTES {
            bail!(types::t!(
                "La imagen pesa demasiado (máximo 256 KB).",
                "The image is too large (256 KB maximum)."
            ));
        }
        let (width, height, mut pixels) = decode(kind, bytes)?;
        let mut slim = false;
        let height = match kind {
            Kind::Skin => {
                slim = height == 64 && is_slim(&pixels);
                pixels = normalise_skin(pixels, height == 32);
                64
            }
            Kind::Cape => height,
        };
        Ok(Self {
            id: identify(width, height, &pixels),
            png: encode(width, height, &pixels)?,
            slim,
        })
    }

    pub fn from_data_url(kind: Kind, url: &str) -> anyhow::Result<Self> {
        let bytes = url
            .strip_prefix(DATA_URL)
            .and_then(|data| STANDARD.decode(data).ok())
            .context(types::t!("Imagen no válida.", "Invalid image."))?;
        Self::read(kind, &bytes)
    }

    pub fn data_url(&self) -> String {
        format!("{DATA_URL}{}", STANDARD.encode(&self.png))
    }

    pub fn image(&self) -> Image {
        Image {
            id: self.id.clone(),
            image: self.data_url(),
        }
    }

    pub fn model(&self) -> &'static str {
        if self.slim {
            "slim"
        } else {
            "classic"
        }
    }
}

/// "classic" or "slim"; anything else never reaches a URL or a form.
pub fn model_param(model: &str) -> anyhow::Result<&'static str> {
    match model {
        "classic" => Ok("classic"),
        "slim" => Ok("slim"),
        _ => bail!(types::t!("Modelo de brazos no válido.", "Invalid arm model.")),
    }
}

fn decode(kind: Kind, bytes: &[u8]) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    let damaged = || types::t!("El PNG está dañado.", "The PNG is damaged.");
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        bail!(types::t!("La imagen tiene que ser un PNG.", "The image must be a PNG."));
    }
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().with_context(damaged)?;
    let (width, height) = (reader.info().width, reader.info().height);
    // Checked from the header, so a huge declared size never allocates memory.
    if !kind.accepts(width, height) {
        bail!(kind.size_error());
    }
    let mut buffer = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buffer).with_context(damaged)?;
    buffer.truncate(frame.buffer_size());
    let pixels = match frame.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::GrayscaleAlpha => buffer
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        _ => bail!(damaged()),
    };
    if pixels.len() != width as usize * height as usize * 4 {
        bail!(damaged());
    }
    Ok((width, height, pixels))
}

fn encode(width: u32, height: u32, pixels: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(out)
}

/// The colour of a fully transparent pixel is never seen and some programs change it.
fn identify(width: u32, height: u32, pixels: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(width.to_be_bytes());
    hash.update(height.to_be_bytes());
    for pixel in pixels.as_chunks::<4>().0 {
        hash.update(if pixel[3] == 0 { &[0; 4] } else { pixel });
    }
    hex::encode(hash.finalize())
}

fn offset(x: usize, y: usize) -> usize {
    (y * SIDE + x) * 4
}

/// Thin arms leave these columns of the arms unused: transparent, or black or white once another program flattened it.
fn is_slim(pixels: &[u8]) -> bool {
    const UNUSED: [(usize, usize, usize, usize); 4] =
        [(50, 16, 2, 4), (54, 20, 2, 12), (42, 48, 2, 4), (46, 52, 2, 12)];
    let all = |test: fn(&[u8]) -> bool| {
        UNUSED
            .iter()
            .all(|&(x, y, w, h)| (y..y + h).all(|y| (x..x + w).all(|x| test(&pixels[offset(x, y)..offset(x, y) + 4]))))
    };
    all(|p| p[3] == 0) || all(|p| p == [0, 0, 0, 255]) || all(|p| p == [255, 255, 255, 255])
}

/// What Minecraft does with a downloaded skin (`SkinTextureDownloader#processLegacySkin`): old 64×32 skins get the
/// left limbs mirrored from the right ones, and the base layer is made opaque.
fn normalise_skin(mut pixels: Vec<u8>, legacy: bool) -> Vec<u8> {
    pixels.resize(SIDE * SIDE * 4, 0);
    if legacy {
        // x, y, horizontal and vertical distance to the copy, width, height.
        const LIMBS: [(usize, usize, isize, usize, usize, usize); 12] = [
            (4, 16, 16, 32, 4, 4),
            (8, 16, 16, 32, 4, 4),
            (0, 20, 24, 32, 4, 12),
            (4, 20, 16, 32, 4, 12),
            (8, 20, 8, 32, 4, 12),
            (12, 20, 16, 32, 4, 12),
            (44, 16, -8, 32, 4, 4),
            (48, 16, -8, 32, 4, 4),
            (40, 20, 0, 32, 4, 12),
            (44, 20, -8, 32, 4, 12),
            (48, 20, -16, 32, 4, 12),
            (52, 20, -8, 32, 4, 12),
        ];
        for (x, y, dx, dy, w, h) in LIMBS {
            for j in 0..h {
                for i in 0..w {
                    let from = offset(x + i, y + j);
                    let to = offset(x.wrapping_add_signed(dx) + (w - 1 - i), y + dy + j);
                    pixels.copy_within(from..from + 4, to);
                }
            }
        }
    }
    opaque(&mut pixels, 0, 0, 32, 16);
    if legacy {
        hide_flat_hat(&mut pixels);
    }
    opaque(&mut pixels, 0, 16, 64, 32);
    opaque(&mut pixels, 16, 48, 48, 64);
    pixels
}

fn opaque(pixels: &mut [u8], x0: usize, y0: usize, x1: usize, y1: usize) {
    for y in y0..y1 {
        for x in x0..x1 {
            pixels[offset(x, y) + 3] = 255;
        }
    }
}

/// Old skins often filled the hat layer with a solid colour, which Minecraft hides.
fn hide_flat_hat(pixels: &mut [u8]) {
    let hat = || (0..32).flat_map(|y| (32..64).map(move |x| offset(x, y) + 3));
    if hat().all(|alpha| pixels[alpha] >= 128) {
        for alpha in hat() {
            pixels[alpha] = 0;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A PNG painted pixel by pixel.
    pub(crate) fn paint(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| color(x, y))
            .collect();
        encode(width, height, &pixels).unwrap()
    }

    pub(crate) fn solid(color: [u8; 4]) -> Vec<u8> {
        paint(64, 64, |_, _| color)
    }

    fn pixel(texture: &Texture, x: usize, y: usize) -> [u8; 4] {
        let (_, _, pixels) = decode(Kind::Skin, &texture.png).unwrap();
        pixels[offset(x, y)..offset(x, y) + 4].try_into().unwrap()
    }

    #[test]
    fn rejects_what_is_not_a_skin_or_a_cape() {
        let read = |kind, bytes: &[u8]| Texture::read(kind, bytes).is_ok();
        assert!(read(Kind::Skin, &solid([9, 9, 9, 255])));
        assert!(!read(Kind::Skin, &paint(128, 128, |_, _| [0; 4])));
        assert!(read(Kind::Cape, &paint(64, 32, |_, _| [0; 4])));
        assert!(read(Kind::Cape, &paint(512, 256, |_, _| [0; 4])));
        assert!(!read(Kind::Cape, &solid([9, 9, 9, 255])));
        assert!(!read(Kind::Cape, &paint(1024, 512, |_, _| [0; 4])));
        assert!(!read(Kind::Skin, b"GIF89a not a png"));
        assert!(!read(Kind::Skin, &vec![0; MAX_BYTES + 1]));
        let mut broken = solid([9, 9, 9, 255]);
        broken.truncate(60);
        assert!(!read(Kind::Skin, &broken));
    }

    #[test]
    fn reading_again_changes_nothing() {
        // As when the website or Minecraft returns a skin the launcher uploaded.
        let legacy = paint(64, 32, |x, y| {
            [x as u8 * 3, y as u8 * 7, 90, if x % 5 == 0 { 0 } else { 255 }]
        });
        for source in [legacy, solid([1, 2, 3, 0])] {
            let first = Texture::read(Kind::Skin, &source).unwrap();
            let again = Texture::from_data_url(Kind::Skin, &first.data_url()).unwrap();
            assert!(again.id == first.id && again.png == first.png);
        }
    }

    #[test]
    fn identity_is_what_the_player_sees() {
        let id = |color| Texture::read(Kind::Cape, &paint(64, 32, |_, _| color)).unwrap().id;
        assert_eq!(id([1, 2, 3, 0]), id([200, 0, 0, 0]));
        assert_ne!(id([1, 2, 3, 255]), id([200, 0, 0, 255]));
    }

    #[test]
    fn legacy_skins_get_both_legs_and_no_flat_hat() {
        // The front of the right leg (4..8, 20..32) is green.
        let legacy = paint(64, 32, |x, y| {
            if (4..8).contains(&x) && y >= 20 {
                [0, 255, 0, 255]
            } else {
                [10, 10, 10, 255]
            }
        });
        let texture = Texture::read(Kind::Skin, &legacy).unwrap();
        assert_eq!(pixel(&texture, 21, 55), [0, 255, 0, 255]);
        assert_eq!(pixel(&texture, 40, 8)[3], 0);
        assert!(!texture.slim);
    }

    #[test]
    fn base_layer_is_opaque() {
        let texture = Texture::read(Kind::Skin, &solid([5, 5, 5, 0])).unwrap();
        assert_eq!(pixel(&texture, 8, 8)[3], 255);
        assert_eq!(pixel(&texture, 40, 8)[3], 0);
    }

    #[test]
    fn detects_thin_arms() {
        let unused = |x: u32, y: u32| {
            ((50..52).contains(&x) && (16..20).contains(&y))
                || ((54..56).contains(&x) && (20..32).contains(&y))
                || ((42..44).contains(&x) && (48..52).contains(&y))
                || ((46..48).contains(&x) && (52..64).contains(&y))
        };
        let alex = paint(64, 64, |x, y| if unused(x, y) { [0; 4] } else { [80, 120, 60, 255] });
        let texture = Texture::read(Kind::Skin, &alex).unwrap();
        assert!(texture.slim);
        // Still recognised after the clean-up made those columns opaque.
        assert!(Texture::read(Kind::Skin, &texture.png).unwrap().slim);
        assert!(!Texture::read(Kind::Skin, &solid([80, 120, 60, 255])).unwrap().slim);
    }

    #[test]
    fn reads_every_colour_format() {
        let mut gray = Vec::new();
        let mut encoder = png::Encoder::new(&mut gray, 64, 64);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[77; 64 * 64])
            .unwrap();
        let texture = Texture::read(Kind::Skin, &gray).unwrap();
        assert_eq!(pixel(&texture, 8, 8), [77, 77, 77, 255]);
        assert_eq!(
            texture.id,
            Texture::read(Kind::Skin, &solid([77, 77, 77, 255])).unwrap().id
        );
    }

    #[test]
    fn only_known_models() {
        assert_eq!(model_param("slim").unwrap(), "slim");
        assert!(model_param("slim&kind=cape").is_err());
    }
}
