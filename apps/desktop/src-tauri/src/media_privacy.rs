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
                ensure!(!header && data.len() >= 24);
                // FullBox version/flags, creation time and modification time.
                match data[0] {
                    0 => data[4..12].fill(0),
                    1 => data[4..20].fill(0),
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
            (b"mdia", b"minf") => (),
            _ => bail!("Unsupported MP4 box"),
        }
    }
    ensure!(header && content);
    ensure!(!matches!(parent, b"root" | b"moov") || video);
    Ok(video)
}
