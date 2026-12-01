//! QR decoding (rqrr, as upstream) and encoding (SVG).

use anyhow::{Result, bail};

/// Decode all QR codes in an encoded image (PNG/JPEG/...).
pub fn scan_image(bytes: &[u8]) -> Result<Vec<String>> {
    let img = image::load_from_memory(bytes)?.to_luma8();
    scan_luma(img.width() as usize, img.height() as usize, img.as_raw())
}

/// Decode from a grayscale buffer (camera frames from the webview).
pub fn scan_luma(width: usize, height: usize, luma: &[u8]) -> Result<Vec<String>> {
    if luma.len() < width * height {
        bail!("frame buffer too small");
    }
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
        luma[y * width + x]
    });
    let out: Vec<String> = prepared
        .detect_grids()
        .into_iter()
        .filter_map(|g| g.decode().ok().map(|(_, s)| s))
        .collect();
    Ok(out)
}

pub fn to_svg(data: &str) -> Result<String> {
    let code = qrcode::QrCode::new(data.as_bytes())?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .build())
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip() {
        let uri = "otpauth://totp/Example:alice?secret=JBSWY3DPEHPK3PXP&issuer=Example";
        let code = qrcode::QrCode::new(uri.as_bytes()).unwrap();
        let img = code.render::<image::Luma<u8>>().module_dimensions(4, 4).build();
        let found = super::scan_luma(img.width() as usize, img.height() as usize, img.as_raw()).unwrap();
        assert_eq!(found, vec![uri.to_string()]);
    }
}
