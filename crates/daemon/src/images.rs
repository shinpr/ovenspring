//! The images a tracker hosts in an issue, stored for agents in `sources/issue-images/<key>/`
//! beside the snapshot, never inside `sources/issues/`.
//!
//! A snapshot with images ends with a blank line and a pointer line naming its index,
//! `index-<h16>.md`, where `<h16>` is the hash of the text before that ending. The daemon trusts an
//! index only through that hash (`bound_index`), so it never parses the requester's text, and an
//! index written for text that never became the snapshot is never acted on.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Cursor, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use ovenspring_integrations::tracker::{Tracker, TrackerImage};
use resvg::{tiny_skia, usvg};
use sha2::{Digest as _, Sha256};

/// The longer side of a PNG drawn from an SVG, at most: a hostile SVG's declared size cannot set
/// the canvas size, and the bound is above the size the agent CLIs scale images down to.
const PNG_SIDE_MAX: f32 = 2048.0;

/// The data memory the converter process may hold, at most: the heap and every private writable
/// mapping. A PNG copy needs a canvas of at most 2048 × 2048 pixels (16 MiB) with the layers the
/// renderer stacks on it, or a picture the decoder takes whole, which the `image` crate's default
/// allocation bound and [`decodable`] keep to 512 MiB. Past this budget an allocation fails and
/// the process ends, so a hostile image never takes the host's memory from the daemon.
#[cfg(target_os = "linux")]
const CONVERSION_DATA_MAX: u64 = 1024 * 1024 * 1024;

const NOT_DOWNLOADED: &str = "not downloaded";

const INDEX_HEADING: &str = "# Images in this issue\n\n\
Each line below gives an image the issue shows, by its link in the issue's text, and the local \
file to open to see that image. A line that says \"not downloaded\" has no file yet: the factory \
fills it in once the image is stored.\n\n";

/// The folder under `sources/` that holds one folder of images per issue key.
pub(crate) const FOLDER: &str = "issue-images";

/// `sources/issue-images/<key>`, relative to `sources/`.
pub(crate) fn folder_rel(key: &str) -> String {
    format!("{FOLDER}/{key}")
}

/// The first 16 hex characters of the SHA-256 of `bytes`.
fn h16(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(8)
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

fn index_name(hash: &str) -> String {
    format!("index-{hash}.md")
}

/// The ending a snapshot with images carries after `render()`: a blank line and the pointer line
/// naming `index`. Its length is the same for every index of one folder.
fn ending(index: &Path) -> String {
    format!(
        "\n\nThe images in this issue are listed as local files in {}.\n",
        index.display()
    )
}

/// The snapshot for `render` when the issue has images, and the name of the index it binds in
/// `folder`.
pub(crate) fn snapshot_with_pointer(render: &str, folder: &Path) -> (String, String) {
    let name = index_name(&h16(render.as_bytes()));
    (format!("{render}{}", ending(&folder.join(&name))), name)
}

/// One image line of an index: the file to open for `link`, none while not downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) link: String,
    pub(crate) file: Option<PathBuf>,
}

/// The index a current snapshot binds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Index {
    /// The file name, `index-<h16>.md`.
    pub(crate) name: String,
    pub(crate) entries: Vec<Entry>,
}

impl Index {
    /// The file this index names for `link`, if it lists `link` with one.
    pub(crate) fn file_of(&self, link: &str) -> Option<&Path> {
        self.entries
            .iter()
            .find(|entry| entry.link == link)
            .and_then(|entry| entry.file.as_deref())
    }

    /// Names `file` for `link`.
    pub(crate) fn fill(&mut self, link: &str, file: &Path) {
        for entry in &mut self.entries {
            if entry.link == link {
                entry.file = Some(file.to_path_buf());
            }
        }
    }

    /// Whether this index lists `link` as not downloaded.
    pub(crate) fn awaits(&self, link: &str) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.link == link && entry.file.is_none())
    }
}

pub(crate) fn render_index(entries: &[Entry]) -> String {
    let mut out = String::from(INDEX_HEADING);
    for entry in entries {
        match &entry.file {
            Some(file) => {
                let _ = writeln!(out, "- {}: {}", entry.link, file.display());
            }
            None => {
                let _ = writeln!(out, "- {}: {NOT_DOWNLOADED}", entry.link);
            }
        }
    }
    out
}

/// The image lines of an index the daemon wrote. A line counts only when it starts with `- ` and
/// its link is one a tracker hosts; a link holds no whitespace, so the line splits at its first
/// `": "`.
fn read_entries(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| line.strip_prefix("- ")?.split_once(": "))
        .filter(|(link, _)| TrackerImage::hosted(link))
        .map(|(link, file)| Entry {
            link: link.to_owned(),
            file: (file != NOT_DOWNLOADED).then(|| PathBuf::from(file)),
        })
        .collect()
}

/// The index the snapshot at `snapshot` binds in `folder`: the snapshot's bytes end with the
/// ending naming `index-<h>.md`, `<h>` is the hash of every byte before that ending, and that index
/// exists. A snapshot without such an ending, or no snapshot file, binds none.
pub(crate) fn bound_index(snapshot: &Path, folder: &Path) -> io::Result<Option<Index>> {
    let bytes = match fs::read(snapshot) {
        Ok(bytes) => bytes,
        // Whatever is not a file at the snapshot's path holds no snapshot text.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::IsADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    let length = ending(&folder.join(index_name(&"0".repeat(16)))).len();
    let Some((text, end)) = bytes
        .len()
        .checked_sub(length)
        .and_then(|at| bytes.split_at_checked(at))
    else {
        return Ok(None);
    };
    let name = index_name(&h16(text));
    let path = folder.join(&name);
    if end != ending(&path).as_bytes() {
        return Ok(None);
    }
    match fs::read_to_string(&path) {
        Ok(index) => Ok(Some(Index {
            name,
            entries: read_entries(&index),
        })),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Deletes every file in `folder` that `index` does not name, other indexes included; a named
/// PNG copy keeps the original it was drawn from (the same stem).
pub(crate) fn prune(folder: &Path, index: &Index) -> io::Result<()> {
    let stems: Vec<&str> = index
        .entries
        .iter()
        .filter_map(|entry| entry.file.as_deref()?.file_name()?.to_str())
        .filter_map(|name| name.split('.').next())
        .collect();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let kept = name.to_str().is_some_and(|name| {
            name == index.name || name.split('.').next().is_some_and(|s| stems.contains(&s))
        });
        if !kept {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// One image as the worker downloaded it.
#[derive(Debug)]
pub(crate) struct Download {
    /// The extension the response's `content-type` gives.
    pub(crate) extension: String,
    pub(crate) bytes: Vec<u8>,
    /// The PNG drawn from an SVG, BMP or TIFF image, which agents are shown instead.
    pub(crate) png: Option<Vec<u8>>,
}

impl Download {
    /// The files to store for `link`, by name: the image as served, then its PNG copy. The name
    /// derives from a hash of the link, so tracker text cannot choose a path.
    pub(crate) fn files(&self, link: &str) -> Vec<(String, &[u8])> {
        let stem = h16(link.as_bytes());
        let mut files = vec![(format!("{stem}.{}", self.extension), self.bytes.as_slice())];
        if let Some(png) = &self.png {
            files.push((format!("{stem}.png"), png.as_slice()));
        }
        files
    }
}

/// What the worker did for one image: the download, none when it failed.
#[derive(Debug)]
pub(crate) struct Fetched {
    pub(crate) key: String,
    pub(crate) link: String,
    pub(crate) download: Option<Download>,
}

/// Downloads `image` of the issue `key` with the tracker's own access, and has `ovenspring`, the
/// executable at that path, draw the PNG copy it needs. It runs on its own thread and touches no
/// file: the loop stores what it returns.
pub(crate) fn fetch(
    tracker: &dyn Tracker,
    ovenspring: &Path,
    key: String,
    image: TrackerImage,
) -> Fetched {
    Fetched {
        download: download(tracker, ovenspring, &image),
        key,
        link: image.link,
    }
}

/// A 2xx `image/*` answer, with the PNG copy an SVG, BMP or TIFF image needs; none when the
/// request, the content type or the conversion fails.
fn download(tracker: &dyn Tracker, ovenspring: &Path, image: &TrackerImage) -> Option<Download> {
    let response = tracker.image(image).ok()?;
    if !(200..300).contains(&response.status) {
        return None;
    }
    let extension = extension(response.header("content-type")?)?;
    let png = if converted(&extension) {
        Some(png_copy(ovenspring, &extension, &response.body)?)
    } else {
        None
    };
    Some(Download {
        extension,
        bytes: response.body,
        png,
    })
}

/// The subcommand of `ovenspring` that draws a PNG copy: [`convert`] on stdin to stdout.
pub const CONVERT_COMMAND: &str = "convert-image";

/// The PNG copy drawn by `ovenspring convert-image <extension>` in a process of its own. The
/// image is untrusted, and drawing it can take memory or stack the renderer does not bound: an
/// SVG nests canvases and layers, and an embedded picture is decoded whole. Whatever the drawing
/// exhausts ends that process, not the daemon, and the download counts as failed.
fn png_copy(ovenspring: &Path, extension: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    let mut child = Command::new(ovenspring)
        .args([CONVERT_COMMAND, extension])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // The child reads all of its input before it writes, so writing first cannot block on it.
    let written = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(bytes).is_ok());
    let output = child.wait_with_output().ok()?;
    (written && output.status.success() && !output.stdout.is_empty()).then_some(output.stdout)
}

/// Whether an image with this extension gets a PNG copy.
fn converted(extension: &str) -> bool {
    matches!(extension, "svg" | "bmp" | "tiff")
}

/// The work of `ovenspring convert-image <extension>`, never of the daemon: writes to `output` the
/// PNG copy of the image read from `input`, false when the image cannot be drawn. On Linux it first
/// limits this process's data memory, so a drawing that exceeds the budget ends the process; macOS
/// refuses to lower that limit and does not apply it to mapped memory, so there the drawing runs
/// unlimited in its own process.
pub fn run_converter(
    extension: &str,
    mut input: impl Read,
    mut output: impl io::Write,
) -> io::Result<bool> {
    #[cfg(target_os = "linux")]
    limit_data_memory()?;
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    let Some(png) = convert(extension, &bytes) else {
        return Ok(false);
    };
    output.write_all(&png)?;
    Ok(true)
}

/// Lowers this process's data limit to [`CONVERSION_DATA_MAX`], or keeps a lower one. Linux counts
/// the heap and private writable mappings against it, so it bounds every allocation the drawing
/// makes.
#[cfg(target_os = "linux")]
fn limit_data_memory() -> io::Result<()> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let budget = getrlimit(Resource::Data)
        .maximum
        .map_or(CONVERSION_DATA_MAX, |hard| hard.min(CONVERSION_DATA_MAX));
    setrlimit(
        Resource::Data,
        Rlimit {
            current: Some(budget),
            maximum: Some(budget),
        },
    )?;
    Ok(())
}

/// The PNG copy of an image with this extension (`svg`, `bmp` or `tiff`). None for another
/// extension or an image that cannot be drawn.
fn convert(extension: &str, bytes: &[u8]) -> Option<Vec<u8>> {
    match extension {
        "svg" => svg_png(bytes),
        _ if converted(extension) => raster_png(bytes),
        _ => None,
    }
}

/// The file extension of an `image/<subtype>` content type: `jpeg` is `jpg`, `svg+xml` is `svg`,
/// any other subtype gives its leading `[a-z0-9]` characters (at most 10), or `img` when there are
/// none. Not an image: none.
pub(crate) fn extension(content_type: &str) -> Option<String> {
    let media = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let subtype = media.strip_prefix("image/")?;
    Some(match subtype {
        "jpeg" => "jpg".into(),
        "svg+xml" => "svg".into(),
        _ => {
            let lead: String = subtype
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                .take(10)
                .collect();
            if lead.is_empty() { "img".into() } else { lead }
        }
    })
}

/// The families tried in order for each generic family. The first is fontdb's default, a Windows
/// and macOS font; the others are assumed values, the default fonts of common Linux hosts
/// (DejaVu on Debian and Ubuntu, Liberation on Fedora and RHEL, Noto elsewhere).
const SERIF_FAMILIES: [&str; 4] = [
    "Times New Roman",
    "DejaVu Serif",
    "Liberation Serif",
    "Noto Serif",
];
const SANS_SERIF_FAMILIES: [&str; 4] = ["Arial", "DejaVu Sans", "Liberation Sans", "Noto Sans"];
const MONOSPACE_FAMILIES: [&str; 4] = [
    "Courier New",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
];

/// Points the generic families at installed fonts. fontdb names Windows and macOS fonts for
/// them, and `serif` is the renderer's last resort for any family, so on a host without those
/// fonts the text of an SVG would be left out of its copy.
fn name_generic_families(fonts: &mut usvg::fontdb::Database) {
    if let Some(family) = first_installed(fonts, &SERIF_FAMILIES) {
        fonts.set_serif_family(family);
    }
    if let Some(family) = first_installed(fonts, &SANS_SERIF_FAMILIES) {
        fonts.set_sans_serif_family(family);
    }
    if let Some(family) = first_installed(fonts, &MONOSPACE_FAMILIES) {
        fonts.set_monospace_family(family);
    }
}

fn first_installed(
    fonts: &usvg::fontdb::Database,
    families: &[&'static str],
) -> Option<&'static str> {
    families.iter().copied().find(|family| {
        fonts
            .faces()
            .any(|face| face.families.iter().any(|(name, _)| name == family))
    })
}

/// The SVG drawn on white with the system's fonts, scaled down to at most `PNG_SIDE_MAX` pixels
/// on its longer side. Only `data:` content inside the SVG is drawn: an `href` to a file or a URL
/// is neither read nor fetched, and an embedded picture too large to decode is left out.
fn svg_png(svg: &[u8]) -> Option<Vec<u8>> {
    let mut options = usvg::Options::default();
    let fonts = Arc::make_mut(&mut options.fontdb);
    fonts.load_system_fonts();
    name_generic_families(fonts);
    let data = usvg::ImageHrefResolver::default_data_resolver();
    options.image_href_resolver.resolve_data = Box::new(move |mime, bytes, options| {
        decodable(&bytes).then(|| data(mime, bytes, options))?
    });
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(svg, &options).ok()?;
    let declared = tree.size();
    // One uniform scale from the longer side, so the whole drawing fits the canvas whichever side
    // is longer.
    let scale = (PNG_SIDE_MAX / declared.width().max(declared.height())).min(1.0);
    // `to_int_size` keeps at least one pixel on a side scaled below one, so a narrow drawing
    // still gets a canvas.
    let size = tiny_skia::Size::from_wh(declared.width() * scale, declared.height() * scale)?
        .to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().ok()
}

/// Whether a picture embedded in an SVG decodes within the allocation the `image` crate allows
/// a BMP or TIFF by default (`image::Limits`), judged from its header before it is decoded: the
/// renderer decodes it at its own size, whatever the canvas. Nested SVG data is drawn on the
/// canvas, so it passes.
fn decodable(bytes: &[u8]) -> bool {
    const DECODED_BYTES_MAX: u64 = 512 * 1024 * 1024;
    match imagesize::blob_size(bytes) {
        Ok(size) => {
            (size.width as u64)
                .saturating_mul(size.height as u64)
                .saturating_mul(4)
                <= DECODED_BYTES_MAX
        }
        Err(_) => true,
    }
}

/// A BMP or TIFF image encoded as PNG.
fn raster_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let mut png = Cursor::new(Vec::new());
    decoded.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str =
        "https://github.com/user-attachments/assets/0f5b6c1e-1111-4222-8333-944455556666";

    fn png_of(bytes: &[u8]) -> image::RgbaImage {
        image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgba8()
    }

    fn rgb(pixel: image::Rgba<u8>) -> [u8; 3] {
        [pixel[0], pixel[1], pixel[2]]
    }

    fn base64(bytes: &[u8]) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    fn solid(color: [u8; 3], format: image::ImageFormat) -> Vec<u8> {
        let picture = image::RgbImage::from_pixel(40, 40, image::Rgb(color));
        let mut out = Cursor::new(Vec::new());
        picture.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    /// An executable at `dir/ovenspring` running `body` as a shell script.
    fn converter(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let path = dir.join("ovenspring");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn the_png_copy_is_what_the_convert_command_writes_for_the_image_on_its_input() {
        let dir = tempfile::tempdir().unwrap();
        let ovenspring = converter(
            dir.path(),
            r#"input=$(cat); printf '%s %s %s' "$1" "$2" "$input""#,
        );
        assert_eq!(
            png_copy(&ovenspring, "svg", b"<svg/>").as_deref(),
            Some(b"convert-image svg <svg/>".as_slice())
        );
    }

    #[test]
    fn a_drawing_that_ends_its_process_gives_no_copy_and_the_caller_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        // As the system ends a process that exhausts its memory, or Rust one that overflows its
        // stack.
        let killed = converter(dir.path(), "cat >/dev/null; kill -KILL $$");
        assert_eq!(png_copy(&killed, "svg", b"<svg/>"), None);
        let failed = converter(dir.path(), "cat >/dev/null; printf partial; exit 1");
        assert_eq!(png_copy(&failed, "tiff", b"II*\0"), None);
    }

    #[test]
    fn an_svg_with_text_is_drawn_to_a_png_showing_the_text() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><text x="5" y="70" font-size="60" font-family="sans-serif" fill="black">Hi</text></svg>"#;
        let png = png_of(&svg_png(svg).unwrap());
        assert_eq!(png.dimensions(), (100, 100));
        let dark = png
            .pixels()
            .filter(|p| rgb(**p).iter().all(|c| *c < 128))
            .count();
        assert!(dark > 20, "the text is drawn ({dark} dark pixels)");
        assert_eq!(rgb(*png.get_pixel(95, 5)), [255, 255, 255]);
    }

    #[test]
    fn a_large_svg_is_drawn_at_most_2048_pixels_on_its_longer_side() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10000" height="5000"><rect width="10000" height="5000" fill="blue"/></svg>"#;
        let png = png_of(&svg_png(svg).unwrap());
        assert_eq!(png.dimensions(), (2048, 1024));
        assert_eq!(rgb(*png.get_pixel(1000, 500)), [0, 0, 255]);
    }

    #[test]
    fn a_tall_svg_is_scaled_by_its_height_and_keeps_its_bottom() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="3000"><rect width="20" height="3000" fill="white"/><rect y="2990" width="20" height="10" fill="red"/></svg>"#;
        let png = png_of(&svg_png(svg).unwrap());
        assert_eq!(png.dimensions(), (14, 2048));
        assert_eq!(rgb(*png.get_pixel(7, 2045)), [255, 0, 0], "the bottom mark");
        assert_eq!(rgb(*png.get_pixel(7, 2030)), [255, 255, 255]);
    }

    #[test]
    fn a_narrow_svg_whose_short_side_scales_below_a_pixel_keeps_one_pixel() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="10000"><rect width="1" height="10000" fill="red"/></svg>"#;
        let png = png_of(&svg_png(svg).unwrap());
        assert_eq!(png.dimensions(), (1, 2048));
        assert_eq!(rgb(*png.get_pixel(0, 2000))[0], 255, "the drawing is there");
    }

    #[test]
    fn an_embedded_picture_is_decodable_only_within_the_image_crates_allocation_bound() {
        let small = solid([255, 0, 0], image::ImageFormat::Png);
        let mut huge = small.clone();
        // The IHDR chunk's width and height, as the header declares them.
        huge[16..24].copy_from_slice(&[0, 0, 0x2e, 0xe0, 0, 0, 0x2e, 0xe0]);
        assert!(decodable(&small));
        assert!(!decodable(&huge), "12000 x 12000 decodes to over 512 MiB");
        assert!(
            decodable(b"<svg/>"),
            "nested SVG data is drawn on the canvas"
        );
    }

    #[test]
    fn a_png_embedded_as_a_data_url_is_drawn_and_a_file_href_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let blue = dir.path().join("blue.png");
        fs::write(&blue, solid([0, 0, 255], image::ImageFormat::Png)).unwrap();
        let red = base64(&solid([255, 0, 0], image::ImageFormat::Png));
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="100" height="100"><image x="0" y="0" width="40" height="40" xlink:href="data:image/png;base64,{red}"/><image x="50" y="50" width="40" height="40" xlink:href="{}"/></svg>"#,
            blue.display()
        );
        let png = png_of(&svg_png(svg.as_bytes()).unwrap());
        assert_eq!(rgb(*png.get_pixel(20, 20)), [255, 0, 0]);
        assert_eq!(rgb(*png.get_pixel(70, 70)), [255, 255, 255]);
    }

    #[test]
    fn bmp_and_tiff_images_are_encoded_as_png() {
        for format in [image::ImageFormat::Bmp, image::ImageFormat::Tiff] {
            let png = png_of(&raster_png(&solid([0, 128, 0], format)).unwrap());
            assert_eq!(png.dimensions(), (40, 40), "{format:?}");
            assert_eq!(rgb(*png.get_pixel(10, 10)), [0, 128, 0], "{format:?}");
        }
    }

    #[test]
    fn a_file_extension_comes_from_the_image_content_type() {
        let cases = [
            ("image/png", Some("png")),
            ("image/jpeg", Some("jpg")),
            ("image/svg+xml", Some("svg")),
            ("image/gif", Some("gif")),
            ("image/webp", Some("webp")),
            ("IMAGE/TIFF; charset=binary", Some("tiff")),
            ("image/x-icon", Some("x")),
            ("image/+weird", Some("img")),
            ("text/html; charset=utf-8", None),
        ];
        for (content_type, expected) in cases {
            assert_eq!(
                extension(content_type).as_deref(),
                expected,
                "{content_type}"
            );
        }
    }

    #[test]
    fn stored_files_are_named_by_the_links_hash() {
        let download = Download {
            extension: "svg".into(),
            bytes: b"<svg/>".to_vec(),
            png: Some(b"png".to_vec()),
        };
        let names: Vec<String> = download.files(LINK).into_iter().map(|(n, _)| n).collect();
        let hash = h16(LINK.as_bytes());
        assert_eq!(hash.len(), 16);
        assert_eq!(names, [format!("{hash}.svg"), format!("{hash}.png")]);
    }

    #[test]
    fn an_index_reads_back_its_lines_and_skips_a_line_whose_link_no_tracker_hosts() {
        let entries = vec![
            Entry {
                link: LINK.into(),
                file: Some(PathBuf::from(
                    "/tmp/state dir/sources/issue-images/A/ab.png",
                )),
            },
            Entry {
                link: "https://uploads.linear.app/x/y".into(),
                file: None,
            },
        ];
        let mut text = render_index(&entries);
        assert!(text.contains(&format!(
            "- {LINK}: /tmp/state dir/sources/issue-images/A/ab.png\n"
        )));
        assert!(text.contains("- https://uploads.linear.app/x/y: not downloaded\n"));
        text.push_str("- https://example.com/a.png: not downloaded\n");
        text.push_str("- https://uploads.linear.app/x z: not downloaded\n");
        assert_eq!(read_entries(&text), entries);
    }

    /// A state-like directory with `A.md` holding `text(folder)` and the folder `issue-images/A`.
    fn bound_fixture(text: impl Fn(&Path) -> String) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("issue-images").join("A");
        fs::create_dir_all(&folder).unwrap();
        let snapshot = dir.path().join("A.md");
        fs::write(&snapshot, text(&folder)).unwrap();
        (dir, snapshot, folder)
    }

    #[test]
    fn a_snapshot_binds_the_index_its_ending_names_only_when_the_hash_matches_and_it_exists() {
        let (_dir, path, folder) =
            bound_fixture(|folder| snapshot_with_pointer("# A: one\n", folder).0);
        assert_eq!(bound_index(&path, &folder).unwrap(), None, "no index yet");
        let (_, name) = snapshot_with_pointer("# A: one\n", &folder);
        let entries = vec![Entry {
            link: LINK.into(),
            file: None,
        }];
        fs::write(folder.join(&name), render_index(&entries)).unwrap();
        assert_eq!(
            bound_index(&path, &folder).unwrap(),
            Some(Index { name, entries })
        );
    }

    #[test]
    fn a_copied_ending_after_other_text_binds_nothing() {
        let (_dir, path, folder) = bound_fixture(|folder| {
            let original = snapshot_with_pointer("# A: one\n", folder).0;
            format!("# A: two, quoting the first\n\n{original}")
        });
        let (_, name) = snapshot_with_pointer("# A: one\n", &folder);
        fs::write(folder.join(&name), render_index(&[])).unwrap();
        assert_eq!(bound_index(&path, &folder).unwrap(), None);
        fs::write(&path, "# A: no images\n").unwrap();
        assert_eq!(bound_index(&path, &folder).unwrap(), None);
        assert_eq!(
            bound_index(&folder.join("absent.md"), &folder).unwrap(),
            None
        );
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert_eq!(bound_index(&path, &folder).unwrap(), None, "a directory");
    }

    #[test]
    fn prune_keeps_the_index_and_the_files_it_names_with_their_originals() {
        let (_dir, _, folder) = bound_fixture(|_| String::new());
        let hash = h16(LINK.as_bytes());
        for name in [
            "index-1111111111111111.md".to_owned(),
            "index-2222222222222222.md".to_owned(),
            format!("{hash}.svg"),
            format!("{hash}.png"),
            "0000000000000000.png".to_owned(),
            "x.part".to_owned(),
        ] {
            fs::write(folder.join(name), "x").unwrap();
        }
        let index = Index {
            name: "index-1111111111111111.md".into(),
            entries: vec![Entry {
                link: LINK.into(),
                file: Some(folder.join(format!("{hash}.png"))),
            }],
        };
        prune(&folder, &index).unwrap();
        let mut left: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut expected = vec![
            format!("{hash}.png"),
            format!("{hash}.svg"),
            "index-1111111111111111.md".to_owned(),
        ];
        expected.sort();
        assert_eq!(left, expected);
    }
}
