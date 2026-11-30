use super::{escape, MAX_TEXT_BYTES};

fn clip(bytes: &[u8]) -> (String, Option<String>) {
    let cut = bytes.len().min(MAX_TEXT_BYTES);
    let text = String::from_utf8_lossy(&bytes[..cut]).into_owned();
    let note = (bytes.len() > cut).then(|| "Showing the first 2 MB of the file.".to_string());
    (text, note)
}

pub fn plain(bytes: &[u8]) -> (String, Option<String>) {
    let (text, note) = clip(bytes);
    (format!("<pre>{}</pre>", escape(&text)), note)
}

pub fn markdown(bytes: &[u8]) -> (String, Option<String>) {
    let (text, note) = clip(bytes);
    let options = pulldown_cmark::Options::ENABLE_TABLES
        | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
        | pulldown_cmark::Options::ENABLE_TASKLISTS;
    let parser = pulldown_cmark::Parser::new_ext(&text, options);
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    // Raw HTML inside Markdown is untrusted: reuse the app's sanitizer.
    (crate::providers::text::sanitize_html(&html), note)
}
