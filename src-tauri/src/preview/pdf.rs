//! PDF pages rendered by Pdfium.
//!
//! The DLL is loaded per preview and unlocked only for the duration of one
//! document: Pdfium itself is not thread-safe, so every call shares one lock.

use std::{io::Cursor, sync::Mutex};

use image::{codecs::jpeg::JpegEncoder, ImageEncoder};
use pdfium_render::prelude::*;

use super::{data_uri, tools};
use crate::error::AppError;

pub const MAX_PAGES: usize = 30;

// Pdfium is not thread-safe: one render at a time.
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

fn fail(message: impl std::fmt::Display) -> AppError {
    AppError::State(format!("PDF preview failed: {message}"))
}

/// Returns (body html, optional note).
///
/// Blocking: call from `spawn_blocking`.
pub fn render(bytes: &[u8]) -> Result<(String, Option<String>), AppError> {
    let _guard = PDFIUM_LOCK.lock()?;

    let directory = tools::pdfium_dir().ok_or_else(|| {
        AppError::Config(
            "pdfium.dll was not found. Put it in src-tauri/resources or set MAILFLOW_PDFIUM_DIR."
                .into(),
        )
    })?;

    let bindings =
        Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&directory))
            .map_err(fail)?;
    let pdfium = Pdfium::new(bindings);
    let document = pdfium.load_pdf_from_byte_slice(bytes, None).map_err(fail)?;

    let total = document.pages().len() as usize;
    let config = PdfRenderConfig::new().set_target_width(1000);

    let mut html = String::new();
    for page in document.pages().iter().take(MAX_PAGES) {
        let bitmap = page.render_with_config(&config).map_err(fail)?;
        // JPEG has no alpha channel; the render config clears every page to
        // white, so dropping it never turns the background black.
        let image = bitmap.as_image().to_rgb8();

        let mut out = Cursor::new(Vec::new());
        JpegEncoder::new_with_quality(&mut out, 80)
            .write_image(
                image.as_raw(),
                image.width(),
                image.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(fail)?;

        html.push_str(&format!(
            r#"<img src="{}" alt="">"#,
            data_uri("image/jpeg", out.get_ref())
        ));
    }

    let note = (total > MAX_PAGES).then(|| format!("Showing the first {MAX_PAGES} of {total} pages."));

    Ok((html, note))
}
