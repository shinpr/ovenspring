//! What makes a downloaded file an image the agents can open, wherever it came from.

use crate::http::{HttpError, Method, Request, Transport, check};

/// The largest image every agent CLI the factory launches opens (OpenCode's ceiling, the smallest
/// documented), and so the most one image download reads.
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// The image types every agent CLI the factory launches shows to its model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl ImageType {
    const ALL: [Self; 4] = [Self::Png, Self::Jpeg, Self::Gif, Self::Webp];

    /// The media type, as `content-type` and Slack's `mimetype` name it.
    #[must_use]
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }

    /// The file extension an image of this type is stored under.
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }
}

/// A downloaded image the agents can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// The type the bytes themselves show.
    pub image_type: ImageType,
    pub bytes: Vec<u8>,
}

impl Image {
    /// The file extension the image is stored under.
    #[must_use]
    pub fn extension(&self) -> &'static str {
        self.image_type.extension()
    }
}

/// Every extension a viewable image is stored under.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    ImageType::ALL.into_iter().map(ImageType::extension)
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
    let image_type = image_type(&response.body)
        .ok_or_else(|| HttpError::Decode("not a viewable image".into()))?;
    Ok(Image {
        image_type,
        bytes: response.body,
    })
}

/// Whether a declared `content_type` is one the agents can open.
#[must_use]
pub fn viewable(content_type: &str) -> bool {
    ImageType::ALL
        .iter()
        .any(|viewable| viewable.media_type() == content_type)
}

/// The type of a viewable image, from the signature its bytes start with.
#[must_use]
pub fn image_type(bytes: &[u8]) -> Option<ImageType> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageType::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageType::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(ImageType::Gif)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(ImageType::Webp)
    } else {
        None
    }
}
