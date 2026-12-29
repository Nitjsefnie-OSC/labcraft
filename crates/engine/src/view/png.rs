//! The PNG of a picture (`docs/ide.md`, 2), drawn from its SVG with the font Hack.

use craft_svg::tree::draw::{resvg, tiny_skia};
use craft_svg::tree::usvg;

/// Pixels for a unit of the drawing.
const SCALE: f32 = 2.0;
/// The largest side and the largest picture, in pixels.
const SIDE: f32 = 16_384.0;
const PIXELS: f32 = 64_000_000.0;
static HACK: &[u8] = include_bytes!("../../../../assets/fonts/Hack-Regular.ttf");

/// The PNG of `svg`, and its scale.
pub(super) fn png(svg: &str) -> Result<(Vec<u8>, f32), String> {
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_font_data(HACK.to_vec());
    let tree = usvg::Tree::from_str(svg, &options).map_err(|error| error.to_string())?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let scale = SCALE.min(SIDE / width).min(SIDE / height).min((PIXELS / (width * height)).sqrt());
    let side = |length: f32| ((length * scale).round() as u32).max(1);
    let mut pixels = tiny_skia::Pixmap::new(side(width), side(height)).ok_or("the picture is too large")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixels.as_mut());
    pixels.encode_png().map(|bytes| (bytes, scale)).map_err(|error| error.to_string())
}
