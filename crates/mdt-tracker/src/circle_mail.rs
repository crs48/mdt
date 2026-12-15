//! Reuse the current client wire types and validation. The deployed relay also
//! accepts legacy Ed25519 slot and inbox statements, exclusively for mail.
use anyhow::{Result, ensure};
use mdt_core::circle_mail::{Envelope, ReadInbox};

#[cfg(feature = "server")]
fn verify_legacy(
    key: &str,
    domain: &[u8],
    fields: impl serde::Serialize,
    signature: &str,
) -> Result<()> {
    use ed25519_dalek::{Signature, VerifyingKey};

    ensure!(mdt_core::document::valid_id(key), "Invalid mailbox key");
    let bytes = mdt_core::circle_mail::domain_bytes(domain, &fields)?;
    let mut public = [0; 32];
    hex::decode_to_slice(key, &mut public)?;
    VerifyingKey::from_bytes(&public)?
        .verify_strict(&bytes, &Signature::from_slice(&hex::decode(signature)?)?)?;
    Ok(())
}

pub(crate) fn verify_envelope(mail: &Envelope) -> Result<()> {
    ensure!(
        mail.ciphertext
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')),
        "Invalid encrypted update"
    );
    #[cfg(feature = "server")]
    if mail.signature.len() == 128 {
        ensure!(
            mdt_core::document::valid_id(&mail.inbox)
                && mail.revision > 0
                && (64..=mdt_core::circle_mail::MAX_CIPHERTEXT).contains(&mail.ciphertext.len()),
            "Invalid encrypted update"
        );
        return verify_legacy(
            &mail.slot,
            b"MDT encrypted slot\0",
            (&mail.inbox, &mail.slot, mail.revision, &mail.ciphertext),
            &mail.signature,
        );
    }
    mail.verify()
}

pub(crate) fn verify_read(read: &ReadInbox, now: u64) -> Result<()> {
    #[cfg(feature = "server")]
    if read.signature.len() == 128 {
        ensure!(
            read.after >= 0 && read.issued.abs_diff(now) <= 120,
            "Invalid inbox read"
        );
        return verify_legacy(
            &read.author,
            b"MDT read roster inbox\0",
            (&read.author, read.after, read.issued),
            &read.signature,
        );
    }
    read.verify(now)
}
