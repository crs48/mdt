//! Conservative header checks for inline previews. Never authorize publication
//! or infer authorship from a detected file type.
use crate::{Attachment, BlobStore, media::MAX_BLOB};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};

impl BlobStore {
    /// Return only the bytes checked against this particular manifest.
    pub fn verified_bytes(&self, file: &Attachment) -> Result<Vec<u8>> {
        file.validate()?;
        let bytes = crate::library::read_bounded(&self.path(&file.hash)?, file.size as usize)?;
        ensure!(
            bytes.len() as u64 == file.size && hex::encode(Sha256::digest(&bytes)) == file.hash,
            "Attachment integrity check failed"
        );
        Ok(bytes)
    }
}

const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 256 * 1024;

/// Check the complete, hash-verified attachment before enabling a decoder.
/// Callers must also compare this result with the signed MIME type.
pub fn preview_mime(bytes: &[u8]) -> Option<&'static str> {
    if !(32..=MAX_BLOB as usize).contains(&bytes.len()) {
        return None;
    }
    let header = &bytes[..bytes.len().min(MAX_HEADER_BYTES)];
    let mime = infer::get(header)?.mime_type();
    match mime {
        "image/jpeg" | "image/png" | "image/webp" if bytes.len() <= MAX_IMAGE_BYTES => {
            match mime {
                "image/png"
                    if &bytes[8..16] != b"\0\0\0\rIHDR"
                        || !bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
                        || bytes.windows(4).any(|w| w == b"acTL") =>
                {
                    return None;
                }
                "image/webp"
                    if !bytes.starts_with(b"RIFF")
                        || u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize
                            != bytes.len() - 8
                        || (&bytes[12..16] == b"VP8X" && bytes[20] & 2 != 0) =>
                {
                    return None;
                }
                "image/jpeg" if !bytes.ends_with(&[0xff, 0xd9]) => return None,
                _ => (),
            }
            let size = imagesize::blob_size(header).ok()?;
            ((1..=8192).contains(&size.width)
                && (1..=8192).contains(&size.height)
                && size.width * size.height <= 16_000_000)
                .then_some(mime)
        }
        "video/mp4" => {
            let len = u32::from_be_bytes(bytes[..4].try_into().ok()?) as usize;
            (len >= 16 && len.is_multiple_of(4) && len <= bytes.len() - 8).then_some(mime)
        }
        "video/webm" | "audio/mpeg" | "audio/ogg" => Some(mime),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    #[test]
    fn inline_images_are_static_and_bounded() {
        let mut png = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        assert_eq!(preview_mime(&png), Some("image/png"));
        for len in 0..png.len() {
            assert_eq!(preview_mime(&png[..len]), None);
        }
        png[16..20].copy_from_slice(&8000u32.to_be_bytes());
        png[20..24].copy_from_slice(&8000u32.to_be_bytes());
        assert_eq!(preview_mime(&png), None);
        assert_eq!(
            preview_mime(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            None
        );
        assert_eq!(preview_mime(&[0; 32]), None);
    }

    #[test]
    fn saves_and_previews_recheck_cached_content() {
        let root = tempfile::tempdir().unwrap();
        let store = BlobStore::open(root.path()).unwrap();
        let path = root.path().join("sample.txt");
        std::fs::write(&path, b"original").unwrap();
        let file = store.import(&path).unwrap();
        assert_eq!(store.verified_bytes(&file).unwrap(), b"original");
        std::fs::write(store.path(&file.hash).unwrap(), b"modified").unwrap();
        assert!(store.verified_bytes(&file).is_err());
    }

    #[test]
    fn video_needs_a_recognized_container() {
        let mut ftyp = *b"\0\0\0\x18ftypisom\0\0\0\0isommp42\0\0\0\x08free";
        assert_eq!(preview_mime(&ftyp), Some("video/mp4"));
        ftyp[3] = 64;
        assert_eq!(preview_mime(&ftyp), None);
    }
}
