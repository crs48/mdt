# What this profile will share

Anything published to MDT is public. A draft or an imported signed file can
exist on this computer before publication. Its contents and neighboring files
stay out of peer responses and public collection exports until the profile
has evidence they are public.

## Signed documents

Receiving a new, verified document from a public peer or tracker adds it to
the public log. Receiving an identical copy of a local import leaves that
import local. The owner can explicitly share their own import. Revisions
retain their existing ancestry and withdrawal checks.

This rule controls this profile's behavior. A signature proves authorship.
Another computer that receives a copy of a signed file can redistribute it.

## Attachments

The local blob cache deduplicates by SHA-256. The profile journal separately
records each hash and length that this profile has either published or
received in full from the network.

```mermaid
flowchart TD
    Import[Draft or local import] --> Cache[Local bytes]
    Cache --> Publish[Author publishes and bytes verify]
    Peer[Peer or tracker sends bytes] --> Check[Verify signed length and SHA-256]
    Publish --> Receipt[Journal public hash and length]
    Check --> Receipt
    Receipt --> Gate{Active public post references these bytes?}
    Gate -- Yes --> Verify[Open and verify the file before serving]
    Gate -- No --> Hold[Do not serve]
```

A signed reference by itself adds no receipt. Public documents without
a receipt show missing media even if the same bytes are in the local cache.
A download still verifies the entire incoming file before deduplicating it.
Rebuilding the index replays the receipts from the journal. Files found on
disk alone never establish public availability.

Blocking an author or withdrawing a post removes that reference from
serving decisions. An independent active public reference can still make
the same previously published bytes available. See [withdrawals](WITHDRAWALS.md).
For a public mirror use the default collection export. An archive that
includes local imports can contain unpublished material.

### Choosing which bytes to publish

In the native composer, choose **Attach** for each new selection. **Keep
originals** includes the filename and all embedded information. **Remove
common metadata** creates renamed copies locally before hashing them. The
original files on disk stay unchanged. The choice applies to new attachments
only. To replace a previous attachment, remove it and attach a new copy.

- For still JPEG, PNG and WebP images, MDT reads the pixels, applies the
  orientation and re-encodes the image without the original EXIF, thumbnails,
  profiles or comments. Check the copy for changes in color and JPEG quality.
  Both source and copy must fit the preview limits of 10 MiB, 16 million
  pixels and 8192 pixels per side.
- For standard MP4 video up to 50 MiB, MDT clears movie, track and media
  [metadata boxes](https://developer.apple.com/documentation/quicktime-file-format/metadata_atoms_and_types),
  user data, header dates and handler names. It rejects fragmented files
  and tracks other than audio and video, including timed location tracks.
  Encoded streams, codec details and sample tables remain intact and can
  still identify a recording or device.
- If a copy cannot be made, the selection is rejected. No original is
  substituted. Review what people can see and hear before publishing.

The CLI, signed file imports and already published posts retain their existing
bytes. Removing tags from a later copy cannot recall the original from peers.
