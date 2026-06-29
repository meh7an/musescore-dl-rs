use anyhow::{anyhow, Context, Result};
use printpdf::{Image, ImageTransform, Mm, PdfDocument};
use std::io::{BufWriter, Cursor};
use std::path::Path;
use tiny_skia::Pixmap;
use usvg::{Options, Tree};

/// A4 dimensions in millimetres.
const A4_WIDTH_MM: f32 = 210.0;
const A4_HEIGHT_MM: f32 = 297.0;

/// Target render resolution in pixels per inch.
const TARGET_DPI: f32 = 150.0;

/// Rasterizes an SVG byte slice to a Pixmap, scaled to fit A4 at TARGET_DPI.
fn svg_to_pixmap(svg_bytes: &[u8]) -> Result<Pixmap> {
    let options = Options::default();
    let tree = Tree::from_data(svg_bytes, &options)
        .map_err(|e| anyhow!("failed to parse SVG: {e}"))?;

    let svg_size = tree.size();

    // Target pixel dimensions for A4 at 150 DPI.
    let target_w = (A4_WIDTH_MM / 25.4 * TARGET_DPI) as u32;
    let target_h = (A4_HEIGHT_MM / 25.4 * TARGET_DPI) as u32;

    // Scale uniformly to fit within the target box.
    let scale = (target_w as f32 / svg_size.width())
        .min(target_h as f32 / svg_size.height());

    let render_w = (svg_size.width() * scale).round() as u32;
    let render_h = (svg_size.height() * scale).round() as u32;

    let mut pixmap = Pixmap::new(render_w, render_h)
        .ok_or_else(|| anyhow!("failed to allocate pixmap ({render_w}x{render_h})"))?;

    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    Ok(pixmap)
}

/// Converts SVG bytes to PNG bytes, rasterized at A4 / TARGET_DPI.
pub fn svg_to_png(svg_bytes: &[u8]) -> Result<Vec<u8>> {
    let pixmap = svg_to_pixmap(svg_bytes)?;
    pixmap
        .encode_png()
        .map_err(|e| anyhow!("failed to encode PNG: {e}"))
}

/// Assembles a PDF from a slice of PNG byte buffers and writes it to `output`.
/// Each PNG becomes one A4 page.
pub fn assemble_pdf(pages: &[Vec<u8>], title: &str, output: &Path) -> Result<()> {
    if pages.is_empty() {
        return Err(anyhow!("cannot assemble a PDF with zero pages"));
    }

    let (doc, first_page_idx, first_layer_idx) =
        PdfDocument::new(title, Mm(A4_WIDTH_MM as f64), Mm(A4_HEIGHT_MM as f64), "Layer 1");

    for (i, png_bytes) in pages.iter().enumerate() {
        let (page_idx, layer_idx) = if i == 0 {
            (first_page_idx.clone(), first_layer_idx.clone())
        } else {
            doc.add_page(Mm(A4_WIDTH_MM as f64), Mm(A4_HEIGHT_MM as f64), "Layer 1")
        };

        let layer = doc.get_page(page_idx).get_layer(layer_idx);

        let decoder = image::codecs::png::PngDecoder::new(Cursor::new(png_bytes))
            .context("failed to decode PNG page")?;

        let image = Image::try_from(decoder).context("failed to create PDF image from PNG")?;

        image.add_to_layer(layer, ImageTransform {
            translate_x: Some(Mm(0.0)),
            translate_y: Some(Mm(0.0)),
            scale_x: Some(A4_WIDTH_MM as f64 / image.image.width.0 as f64 * (TARGET_DPI as f64 / 25.4)),
            scale_y: Some(A4_HEIGHT_MM as f64 / image.image.height.0 as f64 * (TARGET_DPI as f64 / 25.4)),
            ..Default::default()
        });
    }

    let file = std::fs::File::create(output)
        .with_context(|| format!("failed to create output file: {}", output.display()))?;

    doc.save(&mut BufWriter::new(file))
        .context("failed to write PDF")?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <rect width="100" height="100" fill="white"/>
    </svg>"#;

    #[test]
    fn svg_to_png_returns_valid_png_bytes() {
        let png = svg_to_png(MINIMAL_SVG).expect("svg_to_png failed");
        // PNG magic bytes: 0x89 50 4E 47
        assert_eq!(&png[0..4], &[0x89, 0x50, 0x4E, 0x47]);
    }

    #[test]
    fn svg_to_png_errors_on_invalid_svg() {
        assert!(svg_to_png(b"not an svg at all").is_err());
    }

    #[test]
    fn assemble_pdf_errors_on_empty_pages() {
        let output = std::env::temp_dir().join("musescore_empty.pdf");
        assert!(assemble_pdf(&[], "Empty", &output).is_err());
    }

    #[test]
    fn assemble_pdf_writes_nonempty_file() {
        let png = svg_to_png(MINIMAL_SVG).expect("svg_to_png failed");
        let output = std::env::temp_dir().join("musescore_dl_test.pdf");
        assemble_pdf(&[png], "Test Score", &output).expect("assemble_pdf failed");
        assert!(std::fs::metadata(&output).unwrap().len() > 0);
        std::fs::remove_file(&output).ok();
    }

    #[test]
    fn assemble_pdf_handles_multiple_pages() {
        let png = svg_to_png(MINIMAL_SVG).expect("svg_to_png failed");
        let output = std::env::temp_dir().join("musescore_dl_multipage.pdf");
        assemble_pdf(&[png.clone(), png], "Multi Page", &output).expect("assemble_pdf failed");
        assert!(std::fs::metadata(&output).unwrap().len() > 0);
        std::fs::remove_file(&output).ok();
    }
}
