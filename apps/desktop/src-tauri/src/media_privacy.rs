//! Local, opt-in preparation of a copy *before* importing anything into the blob cache.
use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use mdt_core::{Attachment, BlobStore, library::read_bounded, media::MAX_BLOB, preview_mime};
use std::{io::Cursor, path::Path};

pub fn import_copy(blobs: &BlobStore, path: &Path) -> Result<Attachment> {
    let mut bytes = read_bounded(path, MAX_BLOB as usize)?;
    let mime = preview_mime(&bytes);
    let name = match mime {
        Some("video/mp4") => {
            scrub_mp4(&mut bytes, b"root")
                .context("Cannot remove tags from this MP4. Choose a standard video with only video and audio tracks.")?;
            "video.mp4"
        }
        Some("image/jpeg" | "image/png" | "image/webp") => {
            bytes = encode_pixels(&bytes).context("Cannot create a clean copy of this image.")?;
            match mime {
                Some("image/jpeg") => "photo.jpg",
                Some("image/png") => "photo.png",
                _ => "photo.webp",
            }
        }
        _ => bail!(
            "Choose a static JPEG, PNG or WebP up to 10 MiB and 16 MP, or a standard MP4 up to 50 MiB. No originals were attached."
        ),
    };
    ensure!(
        preview_mime(&bytes) == mime,
        "Cannot preview the prepared copy within the size limits. No originals were attached."
    );
    blobs.import_bytes(name, &bytes)
}

// Feed only pixels to a fresh encoder. Apply EXIF orientation before discarding
// the metadata, including thumbnails, GPS, camera tags, profiles and comments.
fn encode_pixels(input: &[u8]) -> Result<Vec<u8>> {
    let format = image::guess_format(input)?;
    ensure!(matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ));
    let mut reader = ImageReader::with_format(Cursor::new(input), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    ensure!(u64::from(width) * u64::from(height) <= 16_000_000);
    let orientation = decoder.orientation()?;
    let mut pixels = DynamicImage::from_decoder(decoder)?;
    pixels.apply_orientation(orientation);
    let mut output = Cursor::new(Vec::new());
    pixels.write_to(&mut output, format)?;
    Ok(output.into_inner())
}

// Only descend root -> moov -> trak -> mdia. Replace whole metadata boxes
// with zeroed, same-size free space to keep every media offset unchanged.
// Do not attempt to rewrite encoded audio/video, codec data or sample tables.
fn scrub_mp4(mut boxes: &mut [u8], parent: &[u8; 4]) -> Result<bool> {
    let mut header = false;
    let mut content = false;
    let mut video = false;
    let mut media_info = false;
    while !boxes.is_empty() {
        ensure!(boxes.len() >= 8);
        let len = u32::from_be_bytes(boxes[..4].try_into()?) as usize;
        // A bounded, ordinary MP4 only. Reject open-ended and extended boxes.
        ensure!((8..=boxes.len()).contains(&len));
        let (item, rest) = boxes.split_at_mut(len);
        boxes = rest;
        let (prefix, data) = item.split_at_mut(8);
        match (parent, &prefix[4..]) {
            (_, b"udta" | b"meta" | b"uuid" | b"free" | b"skip") => {
                prefix[4..].copy_from_slice(b"free");
                data.fill(0);
            }
            (b"root", b"ftyp") if !header => header = true,
            (b"root", b"mdat") if !data.is_empty() => content = true,
            (b"root", b"moov") if !video => video = scrub_mp4(data, b"moov")?,
            (b"moov", b"trak") => {
                video |= scrub_mp4(data, b"trak")?;
                content = true;
            }
            (b"trak", b"edts") => (),
            (b"trak", b"mdia") if !content => {
                video = scrub_mp4(data, b"mdia")?;
                content = true;
            }
            (b"moov", b"mvhd") | (b"trak", b"tkhd") | (b"mdia", b"mdhd") => {
                let min_len = match &prefix[4..] {
                    b"mvhd" => 100,
                    b"tkhd" => 84,
                    _ => 24,
                };
                ensure!(!header && data.len() >= min_len);
                // FullBox version/flags, creation time and modification time.
                match data[0] {
                    0 => data[4..12].fill(0),
                    1 if data.len() >= min_len + 12 => data[4..20].fill(0),
                    _ => bail!("Unsupported MP4 header version"),
                }
                header = true;
            }
            (b"mdia", b"hdlr") if !content => {
                ensure!(data.len() >= 24);
                // Reject timed metadata tracks, including location telemetry.
                video = match &data[8..12] {
                    b"vide" => true,
                    b"soun" => false,
                    _ => bail!("Unexpected MP4 track"),
                };
                data[24..].fill(0);
                content = true;
            }
            (b"mdia", b"minf") if !media_info && data.len() >= 8 => media_info = true,
            _ => bail!("Unsupported MP4 box"),
        }
    }
    ensure!(header && content);
    ensure!(parent != b"mdia" || media_info);
    ensure!(!matches!(parent, b"root" | b"moov") || video);
    Ok(video)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;
    use std::fs;

    fn sample(format: ImageFormat) -> Vec<u8> {
        let mut image = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(3, 2)
            .write_to(&mut image, format)
            .unwrap();
        image.into_inner()
    }

    #[test]
    fn jpeg_copy_preserves_orientation_without_original_tags_or_name() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = BlobStore::open(root.path())?;
        let source = root.path().join("home-address.jpg");
        let mut jpeg = sample(ImageFormat::Jpeg);
        // APP1 EXIF, little-endian TIFF, orientation 6 (rotate 90°).
        let exif =
            b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0GPS-TEST";
        let size = ((exif.len() + 2) as u16).to_be_bytes();
        jpeg.splice(2..2, [b"\xff\xe1".as_slice(), &size, exif].concat());
        fs::write(&source, &jpeg)?;
        let file = import_copy(&store, &source)?;
        let bytes = store.verified_bytes(&file)?;
        assert_eq!(file.name, "photo.jpg");
        assert_eq!(file.mime, "image/jpeg");
        assert_eq!(image::load_from_memory(&bytes)?.dimensions(), (2, 3));
        assert!(!bytes.windows(4).any(|w| w == b"Exif" || w == b"GPS-"));
        assert_eq!(fs::read(&source)?, jpeg);
        assert_eq!(fs::read_dir(root.path().join("blobs"))?.count(), 1);
        Ok(())
    }

    #[test]
    fn detect_content_and_never_fall_back_to_the_original() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = BlobStore::open(root.path())?;
        let source = root.path().join("personal.jpg");
        fs::write(&source, b"private text")?;
        assert!(import_copy(&store, &source).is_err());
        assert_eq!(fs::read_dir(root.path().join("blobs"))?.count(), 0);
        for (format, name) in [
            (ImageFormat::Png, "photo.png"),
            (ImageFormat::WebP, "photo.webp"),
        ] {
            fs::write(&source, sample(format))?;
            let file = import_copy(&store, &source)?;
            assert_eq!(file.name, name);
            assert_eq!(
                image::load_from_memory(&store.verified_bytes(&file)?)?.dimensions(),
                (3, 2)
            );
        }
        Ok(())
    }

    fn atom(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let len = ((data.len() + 8) as u32).to_be_bytes();
        [len.as_slice(), kind, data].concat()
    }

    fn movie(kind: &[u8; 4]) -> Vec<u8> {
        let mut header = [0; 112];
        header[4..12].copy_from_slice(b"CAM-TIME");
        let mut handler = [0; 32];
        handler[8..12].copy_from_slice(kind);
        handler[24..].copy_from_slice(b"CAM-NAME");
        let media = [
            atom(b"mdhd", &header),
            atom(b"hdlr", &handler),
            atom(b"minf", &[0; 8]),
            atom(b"meta", b"CAM-INFO"),
        ]
        .concat();
        let track = [
            atom(b"tkhd", &header),
            atom(b"mdia", &media),
            atom(b"udta", b"CAM-GPS"),
        ]
        .concat();
        header[0] = 1;
        header[12..20].copy_from_slice(b"CAM-DATE");
        let movie = [
            atom(b"mvhd", &header),
            atom(b"trak", &track),
            atom(b"meta", b"CAM-MODEL"),
        ]
        .concat();
        [
            atom(b"ftyp", b"isom\0\0\0\0isommp42"),
            atom(b"moov", &movie),
            atom(b"free", b"CAM-INFO"),
            atom(b"mdat", b"encoded samples"),
        ]
        .concat()
    }

    #[test]
    fn remove_movie_tags_and_dates_without_shifting_or_rewriting_samples() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = BlobStore::open(root.path())?;
        let source = root.path().join("family-trip.mp4");
        let video = movie(b"vide");
        fs::write(&source, &video)?;
        let file = import_copy(&store, &source)?;
        let copy = store.verified_bytes(&file)?;
        assert_eq!(file.name, "video.mp4");
        assert_eq!(file.mime, "video/mp4");
        assert_eq!(copy.len(), video.len());
        assert!(copy.ends_with(&atom(b"mdat", b"encoded samples")));
        assert!(!copy.windows(4).any(|w| w == b"CAM-"));
        assert_eq!(fs::read(&source)?, video);
        Ok(())
    }

    #[test]
    fn reject_unknown_tracks_and_incomplete_containers() {
        assert!(scrub_mp4(&mut movie(b"meta"), b"root").is_err());
        assert!(scrub_mp4(&mut movie(b"soun"), b"root").is_err());
        let video = movie(b"vide");
        for n in 0..video.len() {
            assert!(scrub_mp4(&mut video[..n].to_owned(), b"root").is_err());
        }
    }
}
