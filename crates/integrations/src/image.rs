//! What makes a downloaded file an image the agents can open, wherever it came from.

use crate::http::{HttpError, Method, Request, Transport, check};

/// The image types every agent CLI the factory launches shows to its model, each with the file
/// extension it is stored under.
const VIEWABLE: [(&str, &str); 4] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
];

/// The largest image every agent CLI the factory launches opens (OpenCode's ceiling, the smallest
/// documented), and so the most one image download reads.
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// A downloaded image the agents can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// `image/png`, `image/jpeg`, `image/gif` or `image/webp`, as the bytes themselves show.
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl Image {
    /// The file extension the image is stored under; `None` for a type the agents cannot open.
    #[must_use]
    pub fn extension(&self) -> Option<&'static str> {
        VIEWABLE
            .iter()
            .find(|(content_type, _)| *content_type == self.content_type)
            .map(|(_, extension)| *extension)
    }
}

/// Every extension a viewable image is stored under.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    VIEWABLE.iter().map(|(_, extension)| *extension)
}

/// Downloads `url` with `headers`, reading at most [`MAX_BYTES`]. The answer is accepted by the
/// image signature its bytes start with, not by its `content-type`: a sign-in page can come back
/// as `200 text/html`, and correct downloads under any type.
pub(crate) fn download<T: Transport + ?Sized>(
    transport: &T,
    url: String,
    headers: Vec<(String, String)>,
) -> Result<Image, HttpError> {
    let request = Request {
        method: Method::Get,
        url,
        headers,
        body: None,
        raw: None,
        limit: Some(MAX_BYTES),
    };
    let response = check(&request, transport.send(&request)?)?;
    let content_type = image_type(&response.body)
        .ok_or_else(|| HttpError::Decode("not a viewable image".into()))?;
    Ok(Image {
        content_type: content_type.to_owned(),
        bytes: response.body,
    })
}

/// Whether a declared `content_type` is one the agents can open.
#[must_use]
pub fn viewable(content_type: &str) -> bool {
    VIEWABLE
        .iter()
        .any(|(viewable, _)| *viewable == content_type)
}

/// The type of a viewable image, from the signature its bytes start with.
#[must_use]
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}
