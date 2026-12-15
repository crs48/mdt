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
