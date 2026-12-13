//! A picture a person gives an agent or a team (ADR-0084): a small PNG, JPEG or WebP, kept by the hash of its bytes. What a
//! file or a name claims is never believed: the kind and the size in pixels are read from the bytes themselves. SVG is not taken,
//! because it can run scripts.

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::reason::Reason;

/// Most bytes of a picture.
pub const MAX_PICTURE_BYTES: usize = 256 * 1024;
/// Most pixels on a side, so that a small file cannot ask for a very large drawing.
pub const MAX_PICTURE_SIDE: u32 = 1024;

fn refused<const N: usize>(code: &'static str, args: [(&'static str, String); N]) -> Error {
    Error::Refused(Box::new(Reason::new(code, args)))
}

fn broken() -> Error {
    refused("picture.broken", [])
}

/// The kinds of picture taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureKind {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP, still.
    Webp,
}

impl PictureKind {
    /// Its media type.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

/// A picture that passed the checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    kind: PictureKind,
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

impl Picture {
    /// Check bytes somebody gave: how many, which kind they really are, that they are whole, and how large the drawing is.
    pub fn read(bytes: Vec<u8>) -> Result<Self> {
        if bytes.len() > MAX_PICTURE_BYTES {
            return Err(refused("picture.too_large", [("max", (MAX_PICTURE_BYTES / 1024).to_string())]));
        }
        let (kind, size) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            (PictureKind::Png, png_size(&bytes))
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            (PictureKind::Jpeg, jpeg_size(&bytes))
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            (PictureKind::Webp, webp_size(&bytes))
        } else {
            return Err(refused("picture.kind", []));
        };
        let (width, height) = size.ok_or_else(broken)?;
        if !(1..=MAX_PICTURE_SIDE).contains(&width) || !(1..=MAX_PICTURE_SIDE).contains(&height) {
            return Err(refused("picture.size", [("max", MAX_PICTURE_SIDE.to_string())]));
        }
        Ok(Self { kind, width, height, bytes })
    }

    /// Which kind it is.
    pub fn kind(&self) -> PictureKind {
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
}

/// Whether a text could be the name of a picture: 64 lowercase hexadecimal characters.
pub fn is_picture_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn be16(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

pub(crate) fn le(bytes: &[u8], at: usize, count: usize) -> Option<u32> {
    bytes.get(at..at + count).map(|part| part.iter().rev().fold(0, |all, b| (all << 8) | u32::from(*b)))
}

/// A PNG is its signature and then chunks, from IHDR to IEND, with nothing after.
pub(crate) fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let (mut at, mut size, mut drawn) = (8, None, false);
    loop {
        let length = be32(bytes, at)? as usize;
        let name = bytes.get(at + 4..at + 8)?;
        let end = at.checked_add(12)?.checked_add(length)?;
        if end > bytes.len() {
            return None;
        }
        match name {
            b"IHDR" if at == 8 && length == 13 => size = Some((be32(bytes, 16)?, be32(bytes, 20)?)),
            b"IHDR" => return None,
            _ if size.is_none() => return None,
            b"IDAT" => drawn = true,
            b"IEND" => return if drawn && end == bytes.len() { size } else { None },
            _ => {}
        }
        at = end;
    }
}

/// A JPEG is segments up to the start of the scan; one of them (a start of frame) says the size. It ends with its end marker.
pub(crate) fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !bytes.ends_with(&[0xFF, 0xD9]) {
        return None;
    }
    let (mut at, mut size) = (2, None);
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        while *bytes.get(at + 1)? == 0xFF {
            at += 1;
        }
        let marker = *bytes.get(at + 1)?;
        at += 2;
        match marker {
            0x01 | 0xD0..=0xD7 => continue,
            0x00 | 0xD8 | 0xD9 => return None,
            _ => {}
        }
        let length = be16(bytes, at)? as usize;
        if length < 2 || at + length > bytes.len() {
            return None;
        }
        match marker {
            0xDA => return size,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                if size.is_some() || length < 8 {
                    return None;
                }
                size = Some((be16(bytes, at + 5)?, be16(bytes, at + 3)?));
            }
            _ => {}
        }
        at += length;
    }
}

/// A WebP is a RIFF file of exactly the length it says, whose first chunk says the size. An animated one is not taken.
pub(crate) fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if le(bytes, 4, 4)? as usize != bytes.len() - 8 {
        return None;
    }
    let (mut at, mut size, mut drawn) = (12, None, false);
    while at < bytes.len() {
        let name = bytes.get(at..at + 4)?;
        let length = le(bytes, at + 4, 4)? as usize;
        let data = bytes.get(at + 8..at.checked_add(8)?.checked_add(length)?)?;
        match name {
            b"VP8X" if at == 12 && length >= 10 => {
                if data[0] & 0x02 != 0 {
                    return None;
                }
                size = Some((le(data, 4, 3)? + 1, le(data, 7, 3)? + 1));
            }
            b"VP8 " => {
                if data.get(3..6)? != [0x9D, 0x01, 0x2A] {
                    return None;
                }
                drawn = true;
                size = size.or(Some((le(data, 6, 2)? & 0x3FFF, le(data, 8, 2)? & 0x3FFF)));
            }
            b"VP8L" => {
                if *data.first()? != 0x2F {
                    return None;
                }
                drawn = true;
                let bits = le(data, 1, 4)?;
                size = size.or(Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1)));
            }
            b"ANIM" | b"ANMF" => return None,
            _ if at == 12 => return None,
            _ => {}
        }
        // A chunk of odd length is padded to an even one.
        at += 8 + length + (length & 1);
    }
    if drawn { size } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        out.extend_from_slice(&[0; 4]);
        out
    }

    fn png(width: u32, height: u32, drawing: usize) -> Vec<u8> {
        let mut head = width.to_be_bytes().to_vec();
        head.extend_from_slice(&height.to_be_bytes());
        head.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend(chunk(b"IHDR", &head));
        out.extend(chunk(b"IDAT", &vec![7; drawing]));
        out.extend(chunk(b"IEND", &[]));
        out
    }

    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, b'J', b'F', 0xFF, 0xC0, 0, 11, 8];
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&[1, 1, 0x11, 0, 0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0x34, 0xFF, 0xD9]);
        out
    }

    fn webp(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        for (name, data) in chunks {
            body.extend_from_slice(*name);
            body.extend_from_slice(&(data.len() as u32).to_le_bytes());
            body.extend_from_slice(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn lossless(width: u32, height: u32) -> Vec<u8> {
        let mut data = vec![0x2F];
        data.extend_from_slice(&((width - 1) | ((height - 1) << 14)).to_le_bytes());
        data
    }

    fn lossy(width: u16, height: u16) -> Vec<u8> {
        let mut data = vec![0, 0, 0, 0x9D, 0x01, 0x2A];
        data.extend_from_slice(&width.to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data
    }

    fn canvas(flags: u8, width: u32, height: u32) -> Vec<u8> {
        let mut data = vec![flags, 0, 0, 0];
        data.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
        data.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
        data
    }

    fn code(bytes: Vec<u8>) -> String {
        match Picture::read(bytes) {
            Err(Error::Refused(reason)) => reason.code.to_string(),
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn the_three_kinds_are_read_from_the_bytes_with_their_size() {
        for (bytes, kind) in [
            (png(256, 128, 10), PictureKind::Png),
            (jpeg(256, 128), PictureKind::Jpeg),
            (webp(&[(b"VP8L", lossless(256, 128))]), PictureKind::Webp),
            (webp(&[(b"VP8 ", lossy(256, 128))]), PictureKind::Webp),
            (webp(&[(b"VP8X", canvas(0, 256, 128)), (b"VP8L", lossless(256, 128))]), PictureKind::Webp),
        ] {
            let picture = Picture::read(bytes.clone()).unwrap();
            assert_eq!((picture.kind(), picture.size()), (kind, (256, 128)));
            assert_eq!(picture.bytes(), bytes);
            assert!(is_picture_hash(&picture.hash()));
        }
    }

    #[test]
    fn what_is_not_one_of_the_kinds_is_refused_whatever_it_is_called() {
        for other in [
            &b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>"[..],
            b"<!DOCTYPE html><p>hi</p>",
            b"GIF89a\x01\x00\x01\x00",
            b"RIFF\x04\x00\x00\x00WAVE",
            b"",
        ] {
            assert_eq!(code(other.to_vec()), "picture.kind", "{other:?}");
        }
    }

    #[test]
    fn a_file_that_is_cut_padded_animated_or_without_a_drawing_is_refused() {
        let whole = png(16, 16, 4);
        let mut padded = whole.clone();
        padded.extend_from_slice(b"<script>");
        let mut empty = b"\x89PNG\r\n\x1a\n".to_vec();
        empty.extend_from_slice(&whole[8..33]);
        empty.extend(chunk(b"IEND", &[]));
        let mut long = whole.clone();
        long[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
        let photo = jpeg(16, 16);
        let mut tail = photo.clone();
        tail.extend_from_slice(b"extra");
        let mut cut = webp(&[(b"VP8L", lossless(16, 16))]);
        cut.pop();
        for bytes in [
            whole[..20].to_vec(),
            whole[..whole.len() - 3].to_vec(),
            padded,
            empty,
            long,
            photo[..8].to_vec(),
            tail,
            vec![0xFF, 0xD8, 0xFF, 0xD9],
            cut,
            webp(&[(b"VP8X", canvas(0x02, 16, 16)), (b"VP8L", lossless(16, 16))]),
            webp(&[(b"VP8X", canvas(0, 16, 16))]),
            webp(&[(b"JUNK", vec![0; 8])]),
        ] {
            assert_eq!(code(bytes.clone()), "picture.broken", "{bytes:?}");
        }
    }

    #[test]
    fn a_picture_too_large_in_bytes_or_in_pixels_is_refused() {
        assert_eq!(code(png(16, 16, MAX_PICTURE_BYTES)), "picture.too_large");
        for bytes in [
            png(MAX_PICTURE_SIDE + 1, 16, 4),
            png(16, 50_000, 4),
            png(0, 16, 4),
            jpeg(60_000, 60_000),
            webp(&[(b"VP8X", canvas(0, 16_000_000, 16)), (b"VP8L", lossless(16, 16))]),
        ] {
            assert_eq!(code(bytes), "picture.size");
        }
    }

    #[test]
    fn only_lowercase_hashes_name_a_picture() {
        assert!(is_picture_hash(&"a1".repeat(32)));
        for bad in ["", "abc", &"A1".repeat(32), &"g1".repeat(32), "../../etc/passwd"] {
            assert!(!is_picture_hash(bad), "{bad}");
        }
    }
}
