//! An image an agent is shown (ADR-0107): a screenshot, a logo, a reference the person attached. It is larger than a
//! [`Picture`](crate::picture::Picture), which is only an avatar, and it is read the same way: the kind and the size come from the
//! bytes themselves, never from a name or a claim. SVG is not taken, because it can run scripts. The bytes are kept once, by the
//! hash of the file; a message carries only an [`ImageRef`].

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::picture::{is_picture_hash, jpeg_size, le, png_size, webp_size};

/// Most bytes of one image.
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Most pixels on a side.
pub const MAX_IMAGE_SIDE: u32 = 8000;
/// Most images on one message.
pub const MAX_IMAGES_PER_MESSAGE: usize = 8;
/// Most images in one request to a model; the oldest beyond it are replaced by a note.
pub const MAX_IMAGES_PER_REQUEST: usize = 20;
/// What an image costs in tokens when the budget is counted (providers charge by size; this is a fair middle).
pub const IMAGE_TOKENS: u64 = 1_200;

/// The kinds of image taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP, still.
    Webp,
    /// GIF (a model sees its first frame).
    Gif,
}

impl ImageKind {
    /// Its media type.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }

    /// The file extension a copy of it is given.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }
}

/// An image that passed the checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    kind: ImageKind,
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

fn refuse(text: impl Into<String>) -> Error {
    Error::InvalidInput(text.into())
}

/// A GIF is a header, a screen size, blocks, and a trailer byte at the very end.
fn gif_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 14 || !bytes.ends_with(&[0x3B]) {
        return None;
    }
    Some((le(bytes, 6, 2)?, le(bytes, 8, 2)?))
}

impl Image {
    /// Check bytes somebody gave: how many, which kind they really are, that they are whole, and how large the drawing is.
    pub fn read(bytes: Vec<u8>) -> Result<Self> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(refuse(format!("An image can be at most {} MB.", MAX_IMAGE_BYTES / (1024 * 1024))));
        }
        let (kind, size) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            (ImageKind::Png, png_size(&bytes))
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            (ImageKind::Jpeg, jpeg_size(&bytes))
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            (ImageKind::Webp, webp_size(&bytes))
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            (ImageKind::Gif, gif_size(&bytes))
        } else {
            return Err(refuse("This is not a PNG, JPEG, WebP or GIF image."));
        };
        let (width, height) =
            size.ok_or_else(|| refuse("This image is damaged or cut short: it cannot be read to the end."))?;
        if !(1..=MAX_IMAGE_SIDE).contains(&width) || !(1..=MAX_IMAGE_SIDE).contains(&height) {
            return Err(refuse(format!("An image can be at most {MAX_IMAGE_SIDE} pixels on a side.")));
        }
        Ok(Self { kind, width, height, bytes })
    }

    /// Which kind it is.
    pub fn kind(&self) -> ImageKind {
        self.kind
    }

    /// Width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The file.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The SHA-256 of the file, which is its name.
    pub fn hash(&self) -> String {
        Sha256::digest(&self.bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// What a message carries in place of the bytes. `alt` says what the image shows, in a few words.
    pub fn reference(&self, alt: impl Into<String>) -> ImageRef {
        ImageRef {
            hash: self.hash(),
            mime: self.kind.mime().to_string(),
            width: self.width,
            height: self.height,
            bytes: self.bytes.len() as u64,
            alt: clean_alt(&alt.into()),
        }
    }

    /// The bytes with the media type, as they are stored.
    pub fn stored(&self) -> StoredImage {
        StoredImage { hash: self.hash(), mime: self.kind.mime().to_string(), bytes: self.bytes.clone() }
    }
}

/// A description kept short and on one line, because it goes into text a model reads.
fn clean_alt(alt: &str) -> String {
    let one_line: String = alt.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    one_line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect()
}

/// An image as a message holds it: where the bytes are kept, and enough to describe it without them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRef {
    /// The SHA-256 of the file: its name in the store.
    pub hash: String,
    /// Its media type.
    pub mime: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Size of the file.
    pub bytes: u64,
    /// What it shows, in a few words (a name or a caption). Never trusted as an instruction.
    #[serde(default)]
    pub alt: String,
}

impl ImageRef {
    /// Whether the hash is well formed, so it can never name a path.
    pub fn is_well_formed(&self) -> bool {
        is_picture_hash(&self.hash)
            && matches!(self.mime.as_str(), "image/png" | "image/jpeg" | "image/webp" | "image/gif")
    }

    /// What a model that cannot read images is told instead.
    pub fn note(&self, reason: &str) -> String {
        if self.alt.is_empty() {
            format!("[an image ({}×{}) is not shown: {reason}]", self.width, self.height)
        } else {
            format!("[the image “{}” ({}×{}) is not shown: {reason}]", self.alt, self.width, self.height)
        }
    }
}

/// An image with its bytes, as the store keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredImage {
    /// The SHA-256 of `bytes`.
    pub hash: String,
    /// The media type.
    pub mime: String,
    /// The file.
    pub bytes: Vec<u8>,
}

impl StoredImage {
    /// Check that what was stored is still what its name says, and still an image.
    pub fn verified(self) -> Result<Image> {
        let image = Image::read(self.bytes)?;
        if image.hash() != self.hash {
            return Err(refuse("A stored image does not match its name."));
        }
        Ok(image)
    }
}

/// Every image of the request, oldest first, as (message index, image index).
fn positions(messages: &[crate::message::Message]) -> Vec<(usize, usize)> {
    messages.iter().enumerate().flat_map(|(m, message)| (0..message.images.len()).map(move |i| (m, i))).collect()
}

/// Take some images out of the messages and say, in the text of the message they were in, that they were there.
fn replace_with_notes(messages: &mut [crate::message::Message], gone: &[(usize, usize)], reason: &str) {
    let mut by_message: std::collections::BTreeMap<usize, Vec<usize>> = std::collections::BTreeMap::new();
    for (m, i) in gone {
        by_message.entry(*m).or_default().push(*i);
    }
    for (m, mut indexes) in by_message {
        indexes.sort_unstable_by(|a, b| b.cmp(a));
        let message = &mut messages[m];
        let mut notes = Vec::new();
        for i in indexes {
            notes.push(message.images.remove(i).note(reason));
        }
        notes.reverse();
        for note in notes {
            if !message.content.is_empty() {
                message.content.push('\n');
            }
            message.content.push_str(&note);
        }
    }
}

/// Take out the images that `reason_of` gives a reason for, and say in the text of their message why each is not shown.
pub fn drop_images(messages: &mut [crate::message::Message], reason_of: impl Fn(&ImageRef) -> Option<String>) {
    for message in messages.iter_mut() {
        let mut notes = Vec::new();
        message.images.retain(|image| match reason_of(image) {
            Some(reason) => {
                notes.push(image.note(&reason));
                false
            }
            None => true,
        });
        for note in notes {
            if !message.content.is_empty() {
                message.content.push('\n');
            }
            message.content.push_str(&note);
        }
    }
}

/// Keep the newest `MAX_IMAGES_PER_REQUEST` images of a request and the first `MAX_IMAGES_PER_MESSAGE` of each message; the rest
/// become a note in the text, so a model is never sent more than it can take and is told what it was not shown.
pub fn limit_images(messages: &mut [crate::message::Message]) {
    let mut gone = Vec::new();
    for (m, message) in messages.iter().enumerate() {
        gone.extend((MAX_IMAGES_PER_MESSAGE..message.images.len()).map(|i| (m, i)));
    }
    replace_with_notes(messages, &gone, "there were too many images in one message");
    let all = positions(messages);
    if all.len() > MAX_IMAGES_PER_REQUEST {
        let old = all[..all.len() - MAX_IMAGES_PER_REQUEST].to_vec();
        replace_with_notes(messages, &old, "it is one of the oldest, and a request carries a limited number of images");
    }
}

/// Take every image out of a request, for a model that cannot read them, and say in the text that they were there.
pub fn strip_images(request: &mut crate::model::ModelRequest, reason: &str) {
    let all = positions(&request.messages);
    replace_with_notes(&mut request.messages, &all, reason);
    request.image_data.clear();
}

/// A 1×1 PNG, written chunk by chunk (the checksums are not read, only the structure). For tests in every crate.
#[doc(hidden)]
pub fn sample_png() -> Vec<u8> {
    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend(name);
        out.extend(data);
        out.extend([0, 0, 0, 0]);
        out
    }
    let mut header = 1u32.to_be_bytes().to_vec();
    header.extend(1u32.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend(chunk(b"IHDR", &header));
    bytes.extend(chunk(b"IDAT", &[0x78, 0x9C, 0x63, 0x00, 0x00]));
    bytes.extend(chunk(b"IEND", &[]));
    bytes
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn png() -> Vec<u8> {
        super::sample_png()
    }

    /// A 3×2 GIF.
    fn gif() -> Vec<u8> {
        let mut bytes = b"GIF89a".to_vec();
        bytes.extend([3, 0, 2, 0, 0, 0, 0]);
        bytes.push(0x3B);
        bytes
    }

    #[test]
    fn a_png_is_read_by_its_bytes() {
        let image = Image::read(png()).unwrap();
        assert_eq!(image.kind(), ImageKind::Png);
        assert_eq!(image.size(), (1, 1));
        assert_eq!(image.hash().len(), 64);
    }

    #[test]
    fn a_gif_is_read_and_a_cut_one_is_refused() {
        let image = Image::read(gif()).unwrap();
        assert_eq!((image.kind(), image.size()), (ImageKind::Gif, (3, 2)));
        let mut cut = gif();
        cut.pop();
        assert!(Image::read(cut).is_err());
    }

    #[test]
    fn what_is_not_an_image_is_refused_whatever_it_is_called() {
        for bytes in
            [b"<svg xmlns='http://www.w3.org/2000/svg'><script>1</script></svg>".to_vec(), b"hello".to_vec(), vec![]]
        {
            assert!(Image::read(bytes).is_err());
        }
        let mut cut = png();
        cut.truncate(40);
        assert!(Image::read(cut).is_err(), "a cut PNG is refused");
    }

    #[test]
    fn a_large_file_and_a_huge_drawing_are_refused() {
        let mut big = png();
        big.resize(MAX_IMAGE_BYTES + 1, 0);
        assert!(Image::read(big).unwrap_err().to_string().contains("MB"));
        let mut wide = png();
        wide[16..20].copy_from_slice(&(MAX_IMAGE_SIDE + 1).to_be_bytes());
        assert!(Image::read(wide).is_err());
    }

    #[test]
    fn the_reference_describes_the_image_without_the_bytes() {
        let reference = Image::read(png()).unwrap().reference("the\nlogin\tscreen");
        assert!(reference.is_well_formed());
        assert_eq!(reference.alt, "the login screen");
        assert!(reference.note("this model cannot read images").contains("the login screen"));
    }

    fn message_with(images: usize) -> crate::message::Message {
        let reference = Image::read(png()).unwrap().reference("shot");
        crate::message::Message::user("see").with_images(vec![reference; images])
    }

    #[test]
    fn stripping_leaves_a_note_in_the_text_and_no_image() {
        let mut request = crate::model::ModelRequest { messages: vec![message_with(2)], ..Default::default() };
        request.image_data.insert("h".into(), std::sync::Arc::new(vec![1]));
        strip_images(&mut request, "this model cannot read images");
        assert!(request.messages[0].images.is_empty());
        assert_eq!(request.messages[0].content.matches("is not shown").count(), 2);
        assert!(request.messages[0].content.starts_with("see\n"));
        assert!(request.image_data.is_empty());
    }

    #[test]
    fn a_request_keeps_the_newest_images_and_notes_the_rest() {
        let mut messages: Vec<_> =
            (0..MAX_IMAGES_PER_REQUEST / 2 + 3).map(|_| message_with(MAX_IMAGES_PER_MESSAGE)).collect();
        let before: usize = messages.iter().map(|m| m.images.len()).sum();
        assert!(before > MAX_IMAGES_PER_REQUEST);
        limit_images(&mut messages);
        let after: usize = messages.iter().map(|m| m.images.len()).sum();
        assert_eq!(after, MAX_IMAGES_PER_REQUEST);
        assert!(messages[0].images.is_empty(), "the oldest message lost its images first");
        assert!(messages.last().unwrap().images.len() == MAX_IMAGES_PER_MESSAGE);
    }

    #[test]
    fn a_message_with_too_many_images_keeps_the_first_ones() {
        let mut messages = vec![message_with(MAX_IMAGES_PER_MESSAGE + 3)];
        limit_images(&mut messages);
        assert_eq!(messages[0].images.len(), MAX_IMAGES_PER_MESSAGE);
        assert_eq!(messages[0].content.matches("too many images").count(), 3);
    }

    #[test]
    fn a_stored_image_that_changed_is_not_believed() {
        let image = Image::read(png()).unwrap();
        let mut stored = image.stored();
        assert!(stored.clone().verified().is_ok());
        stored.hash = "0".repeat(64);
        assert!(stored.verified().is_err());
    }

    #[test]
    fn a_reference_with_a_path_for_a_hash_is_not_well_formed() {
        let mut reference = Image::read(png()).unwrap().reference("x");
        reference.hash = "../../etc/passwd".into();
        assert!(!reference.is_well_formed());
    }
}
