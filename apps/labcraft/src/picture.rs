//! The PNG of `Export the diagram…` (ide.md 2): the SVG of the export, drawn with the font Hack alone, so that it reads the
//! same on every computer.

use labcraft_diagram::SCHEMA;
use labcraft_engine::view::export::{PNG_SCALE, Png, SCHEMA_KEY};
use resvg::{tiny_skia, usvg};

/// The longest side of a picture, and its most pixels: past them its scale goes down.
const SIDE: f64 = 16_384.0;
const PIXELS: f64 = 64_000_000.0;

/// How many pixels a unit takes in the picture of a drawing of that size.
fn scale(width: f64, height: f64) -> f64 {
    PNG_SCALE.min(SIDE / width).min(SIDE / height).min((PIXELS / (width * height)).sqrt())
}

/// Draws `svg`, which names its schema, so that a later export knows the file for one of its own.
pub fn png(svg: &str) -> Result<Png, String> {
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_font_data(labcraft_editor::HACK.to_vec());
    let tree = usvg::Tree::from_str(svg, &options).map_err(|error| error.to_string())?;
    let (width, height) = (f64::from(tree.size().width()), f64::from(tree.size().height()));
    let scale = scale(width, height);
    let pixels = |length: f64| ((length * scale).round() as u32).max(1);
    let (across, down) = (pixels(width), pixels(height));
    let mut picture = tiny_skia::Pixmap::new(across, down).ok_or("the picture does not fit in memory")?;
    let turn = tiny_skia::Transform::from_scale(scale as f32, scale as f32);
    resvg::render(&tree, turn, &mut picture.as_mut());
    let bytes = written(across, down, &picture.take_demultiplied()).map_err(|error| error.to_string())?;
    Ok(Png { bytes, scale })
}

fn written(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.add_text_chunk(SCHEMA_KEY.to_owned(), SCHEMA.to_owned())?;
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size in the header of a PNG.
    fn size(png: &Png) -> (u32, u32) {
        let at = |from: usize| u32::from_be_bytes(png.bytes[from..from + 4].try_into().unwrap());
        assert!(png.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        (at(16), at(20))
    }

    fn drawn(width: u32, height: u32, body: &str) -> Png {
        let ground = format!("<rect width=\"{width}\" height=\"{height}\" style=\"fill: #ffffff\"/>");
        png(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" font-family=\"Hack\" xml:space=\"preserve\">{ground}{body}</svg>")).unwrap()
    }

    #[test]
    fn a_picture_has_two_pixels_for_a_unit_until_it_is_too_large() {
        for ((width, height), pixels, scale) in [
            ((100, 40), (200, 80), 2.0),
            ((8192, 10), (16_384, 20), 2.0),
            ((32_768, 100), (16_384, 50), 0.5),
            ((100, 32_768), (50, 16_384), 0.5),
            ((8000, 8000), (8000, 8000), 1.0),
        ] {
            let picture = drawn(width, height, "");
            assert_eq!((size(&picture), picture.scale), (pixels, scale), "{width} by {height}");
        }
    }

    /// The texts are drawn, with every space of a value, and with Hack whatever fonts the computer has.
    #[test]
    fn a_picture_shows_the_texts() {
        let text = |text: &str| drawn(100, 20, &format!("<text x=\"4\" y=\"14\" font-size=\"12\" style=\"fill: #000000\">{text}</text>")).bytes;
        let (none, one, two) = (drawn(100, 20, "").bytes, text("a b"), text("a  b"));
        assert_ne!(none, one);
        assert_ne!(one, two);
    }
}
