//! Detached hybrid document proofs. A publication is a batch of one.
//! Binary form: Ed and ML-DSA keys, signed header, both signatures, a big-endian
//! 128-bit selection bitmap (bit 0 is leaf 0), and skipped subtree hashes.
//! A receiver must also match the signer against each file's metadata.author.
use crate::{
    Identity,
    document::valid_id,
    identity::{SUITE, author_id},
    tree::{self, Hash, Tree},
};
use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub(crate) const DOMAIN: &[u8] = b"MDT document batch v1\0";
const KEY: usize = crate::identity::HYBRID_KEY;
const HEADER: usize = 4 + 32 + 1 + 32; // Suite, author, count, root.
const PREFIX: usize = KEY + HEADER + 64 + 2420;
const MIN: usize = PREFIX + 16;
const MAX_SINGLE: usize = MIN + tree::MAX.ilog2() as usize * 32;
pub const MAX_PROOF_TEXT: usize = (MAX_SINGLE * 4).div_ceil(3);

fn document_ids(ids: &[String]) -> Result<Vec<Hash>> {
    ensure!((1..=tree::MAX).contains(&ids.len()), "Invalid proof size");
    let mut seen = HashSet::new();
    ids.iter()
        .map(|id| {
            let hash = decode_id(id)?;
            ensure!(seen.insert(hash), "Duplicate document");
            Ok(hash)
        })
        .collect()
}

fn decode_id(id: &str) -> Result<Hash> {
    ensure!(valid_id(id), "Invalid document ID");
    let mut digest = [0; 32];
    hex::decode_to_slice(id, &mut digest)?;
    Ok(digest)
}

struct Proof<'a> {
    prefix: &'a [u8],
    n: usize,
    mask: u128,
    witness: &'a [u8],
}

impl<'a> Proof<'a> {
    fn parse(raw: &'a [u8]) -> Result<Self> {
        // At most one hidden sibling per pair of leaves.
        ensure!(
            (MIN..=MIN + tree::MAX / 2 * 32).contains(&raw.len())
                && (raw.len() - MIN).is_multiple_of(32),
            "Bad proof size"
        );
        let header = &raw[KEY..KEY + HEADER];
        ensure!(header.starts_with(SUITE), "Unknown proof suite");
        let n = header[36] as usize;
        let mask = u128::from_be_bytes(raw[PREFIX..MIN].try_into()?);
        ensure!(
            (1..=tree::MAX).contains(&n) && mask != 0 && mask & !tree::all(n) == 0,
            "Bad proof bitmap"
        );
        let expected = author_id(&raw[..32], &Sha256::digest(&raw[32..KEY]));
        ensure!(expected == header[4..36], "Proof author mismatch");
        Ok(Self {
            prefix: &raw[..PREFIX],
            n,
            mask,
            witness: &raw[MIN..],
        })
    }

    fn author(&self) -> String {
        hex::encode(&self.prefix[KEY + 4..KEY + 36])
    }

    fn tree(&self, ids: &[Hash]) -> Result<Tree> {
        let tree = Tree::parse(self.n, self.mask, ids, self.witness)?;
        ensure!(
            tree.root == self.prefix[KEY + 37..KEY + HEADER],
            "Proof root mismatch"
        );
        Ok(tree)
    }

    fn authenticate(&self) -> Result<()> {
        // Pages, rebuilds and exports often verify consecutive members of the
        // same batch. Remember one exact certificate per thread (under 4 KiB).
        // The author, file hash and inclusion path are still checked for each
        // member. Never use a claimed root or a database lookup as a cache hit.
        thread_local! {
            static LAST_BATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        if self.n > 1 && LAST_BATCH.with_borrow(|bytes| bytes == self.prefix) {
            return Ok(());
        }
        let (key, cert) = self.prefix.split_at(KEY);
        let message = [DOMAIN, &cert[..HEADER]].concat();
        crate::identity::verify_hybrid(key, &message, &cert[HEADER..])?;
        if self.n > 1 {
            LAST_BATCH.with_borrow_mut(|bytes| {
                bytes.clear();
                bytes.extend_from_slice(self.prefix);
            });
        }
        Ok(())
    }

    fn checked(raw: &'a [u8], ids: &[String]) -> Result<(Self, Tree)> {
        let proof = Self::parse(raw)?;
        let tree = proof.tree(&document_ids(ids)?)?;
        proof.authenticate()?;
        Ok((proof, tree))
    }

    fn positions(&self) -> impl Iterator<Item = usize> {
        (0..self.n).filter(|i| self.mask & (1 << i) != 0)
    }

    fn extract(&self, tree: &Tree, index: usize) -> Result<String> {
        let i = self
            .positions()
            .nth(index)
            .ok_or_else(|| anyhow::anyhow!("Missing proof index"))?;
        individual(self.prefix, tree, self.n, i)
    }
}

fn pack(prefix: &[u8], tree: &Tree, n: usize, mask: u128) -> Result<Vec<u8>> {
    let mut raw = [prefix, &mask.to_be_bytes()].concat();
    tree.witness(n, mask, &mut raw)?;
    Ok(raw)
}

fn individual(prefix: &[u8], tree: &Tree, n: usize, i: usize) -> Result<String> {
    Ok(BASE64.encode(pack(prefix, tree, n, 1 << i)?))
}

fn decode(signature: &str) -> Result<Vec<u8>> {
    ensure!(signature.len() <= MAX_PROOF_TEXT, "Oversized proof");
    Ok(BASE64.decode(signature)?)
}

fn signed_tree(identity: &Identity, ids: &[String]) -> Result<(Vec<u8>, Tree)> {
    let ids = document_ids(ids)?;
    let n = ids.len();
    let tree = Tree::parse(n, tree::all(n), &ids, &[])?;
    let prefix = identity.document_certificate(n as u8, &tree.root)?;
    Ok((prefix, tree))
}

/// Sign a compact batch from the author's own validated files.
/// Only the holder of both signing keys can create a new batch.
pub fn sign_batch(identity: &Identity, ids: &[String]) -> Result<Vec<u8>> {
    let (prefix, tree) = signed_tree(identity, ids)?;
    pack(&prefix, &tree, ids.len(), tree::all(ids.len()))
}

/// Like sign_batch, returning standalone proofs in the same order as ids.
pub fn sign(identity: &Identity, ids: &[String]) -> Result<Vec<String>> {
    let (prefix, tree) = signed_tree(identity, ids)?;
    let n = ids.len();
    (0..n).map(|i| individual(&prefix, &tree, n, i)).collect()
}

pub fn verify(author: &str, id: &str, signature: &str) -> Result<()> {
    let raw = decode(signature)?;
    let proof = Proof::parse(&raw)?;
    ensure!(proof.author() == author, "Wrong document author");
    proof.tree(&[decode_id(id)?])?;
    proof.authenticate()
}

/// Structural grouping hint only. Call verify before accepting the document.
pub fn position(signature: &str) -> Result<(String, usize, usize)> {
    let raw = decode(signature)?;
    let proof = Proof::parse(&raw)?;
    ensure!(proof.mask.is_power_of_two(), "Expected one document");
    Ok((
        hex::encode(Sha256::digest(proof.prefix)),
        proof.mask.trailing_zeros() as usize,
        proof.n,
    ))
}

/// Split a previously verified inclusion proof for deduplicated storage.
/// A singleton has no shared certificate and stays inline.
pub fn detach(signature: &str) -> Result<Option<(Vec<u8>, String)>> {
    let raw = decode(signature)?;
    let proof = Proof::parse(&raw)?;
    ensure!(proof.mask.is_power_of_two(), "Expected one document");
    Ok((proof.n > 1).then(|| (proof.prefix.to_vec(), BASE64.encode(&raw[PREFIX..]))))
}

/// Reassemble a stored proof. The caller must still authenticate the file
/// and its author, e.g. with Document::from_parts.
pub fn attach(certificate: &[u8], path: &str) -> Result<String> {
    ensure!(
        certificate.len() == PREFIX && path.len() <= ((MAX_SINGLE - PREFIX) * 4).div_ceil(3),
        "Invalid detached proof size"
    );
    let raw = [certificate, &BASE64.decode(path)?].concat();
    let proof = Proof::parse(&raw)?;
    ensure!(
        proof.n > 1 && proof.mask.is_power_of_two(),
        "Invalid archived proof"
    );
    Ok(BASE64.encode(raw))
}

/// Return the commitment to the supplied keys. This alone does not verify
/// either signature. Call expand or extract before accepting a batch.
pub fn author(raw: &[u8]) -> Result<String> {
    Ok(Proof::parse(raw)?.author())
}

/// Combine any subset of a signed batch, in increasing leaf order.
/// Verify every supplied path and authenticate the shared certificate once.
pub fn combine(items: &[(&str, &str)]) -> Result<Vec<u8>> {
    ensure!((1..=tree::MAX).contains(&items.len()), "Invalid group size");
    let (id, signature) = items[0];
    let first = decode(signature)?;
    let proof = Proof::parse(&first)?;
    let id = decode_id(id)?;
    let mut seen = HashSet::from([id]);
    let mut tree = proof.tree(&[id])?;
    let mut mask = proof.mask;
    for &(id, signature) in &items[1..] {
        let raw = decode(signature)?;
        let next = Proof::parse(&raw)?;
        ensure!(next.prefix == proof.prefix, "Different proof batches");
        ensure!(next.mask > mask, "Documents out of batch order");
        let id = decode_id(id)?;
        ensure!(seen.insert(id), "Duplicate document");
        tree.merge(next.tree(&[id])?)?;
        mask |= next.mask;
    }
    proof.authenticate()?;
    pack(proof.prefix, &tree, proof.n, mask)
}

/// Authenticate a full or sparse batch once and derive standalone proofs.
pub fn expand(ids: &[String], raw: &[u8]) -> Result<Vec<String>> {
    let (proof, tree) = Proof::checked(raw, ids)?;
    proof
        .positions()
        .map(|i| individual(proof.prefix, &tree, proof.n, i))
        .collect()
}

/// Like expand, but only materialize the proof for ids[index].
pub fn extract(ids: &[String], raw: &[u8], index: usize) -> Result<String> {
    ensure!(index < ids.len(), "Missing proof index");
    let (proof, tree) = Proof::checked(raw, ids)?;
    proof.extract(&tree, index)
}

/// Reconstruct the path only. The caller **must** verify the result against
/// the file's author and content ID before accepting the document.
pub(crate) fn extract_unverified(ids: &[String], raw: &[u8], index: usize) -> Result<String> {
    let proof = Proof::parse(raw)?;
    let tree = proof.tree(&document_ids(ids)?)?;
    proof.extract(&tree, index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<String> {
        (0..n).map(|i| hex::encode([i as u8; 32])).collect()
    }

    #[test]
    fn singleton_and_full_and_sparse_batches_are_interchangeable() -> Result<()> {
        let key = Identity::from_seed([7; 32]);
        let signer = key.public_key();
        let ids = ids(128);
        let single = sign(&key, &ids[..1])?.remove(0);
        verify(&signer, &ids[0], &single)?;
        assert_eq!(decode(&single)?.len(), 3913);
        assert!(detach(&single)?.is_none());
        let proofs = sign(&key, &ids)?;
        assert_eq!(expand(&ids, &sign_batch(&key, &ids)?)?, proofs);
        let group = position(&proofs[0])?.0;
        for (i, proof) in proofs.iter().enumerate() {
            assert_eq!(position(proof)?, (group.clone(), i, 128));
            let (cert, path) = detach(proof)?.unwrap();
            assert_eq!(attach(&cert, &path)?, *proof);
        }
        for (indices, size) in [
            ((0..128).collect::<Vec<_>>(), 3913),
            ((32..64).collect(), 3913 + 64),
            (vec![127], 3913 + 224),
            ((0..128).step_by(2).collect(), 3913 + 64 * 32),
        ] {
            let items: Vec<_> = indices
                .iter()
                .map(|&i| (ids[i].as_str(), proofs[i].as_str()))
                .collect();
            let raw = combine(&items)?;
            assert_eq!(author(&raw)?, signer);
            assert_eq!(raw.len(), size);
            let selected: Vec<_> = indices.iter().map(|&i| ids[i].clone()).collect();
            let expanded = expand(&selected, &raw)?;
            assert_eq!(
                expanded,
                indices
                    .iter()
                    .map(|&i| proofs[i].as_str())
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                extract(&selected, &raw, selected.len() - 1)?,
                expanded.last().unwrap().as_str()
            );
            assert!(extract(&selected, &raw, selected.len()).is_err());
        }
        verify(&signer, &ids[0], &proofs[0])?;
        verify(&signer, &ids[127], &proofs[127])?;
        Ok(())
    }

    #[test]
    fn reject_tampered_proofs_and_invalid_selections() -> Result<()> {
        let key = Identity::from_seed([7; 32]);
        let signer = key.public_key();
        let ids = ids(7);
        let proofs = sign(&key, &ids)?;
        let a = (ids[0].as_str(), proofs[0].as_str());
        let b = (ids[5].as_str(), proofs[5].as_str());
        let raw = combine(&[a, b])?;
        let selected = [ids[0].clone(), ids[5].clone()];
        assert_eq!(expand(&selected, &raw)?, [a.1, b.1]);
        let mut bad_signature = raw.clone();
        bad_signature[KEY + HEADER + 64] ^= 1;
        assert!(extract(&selected, &bad_signature, 1).is_err());
        let unverified = extract_unverified(&selected, &bad_signature, 1)?;
        assert!(verify(&signer, b.0, &unverified).is_err());
        assert!(expand(&[ids[5].clone(), ids[0].clone()], &raw).is_err());
        assert!(expand(&selected[..1], &raw).is_err());
        for i in [
            0,
            32,
            KEY,
            KEY + 4,
            KEY + 36,
            KEY + 37,
            KEY + HEADER,
            KEY + HEADER + 64,
            PREFIX,
            PREFIX + 15,
            MIN,
        ] {
            let mut bad = raw.clone();
            bad[i] ^= 1;
            assert!(expand(&selected, &bad).is_err(), "Mutation at {i}");
        }
        for n in [0, KEY, PREFIX, MIN - 1, MIN, raw.len() - 1] {
            assert!(expand(&selected, &raw[..n]).is_err());
        }
        let mut excess = raw.clone();
        excess.push(0);
        assert!(expand(&selected, &excess).is_err());
        assert!(verify(&signer, b.0, a.1).is_err());
        assert!(verify(&ids[1], a.0, a.1).is_err());
        assert!(verify(&signer, a.0, &format!("{}=", a.1)).is_err());
        assert!(verify(&signer, a.0, &key.sign(b"message")).is_err());
        assert!(combine(&[a, a]).is_err());
        assert!(combine(&[b, a]).is_err());
        let other = sign(&key, &ids[3..])?;
        assert!(combine(&[a, (b.0, &other[2])]).is_err());
        assert!(combine(&[]).is_err());
        assert!(sign(&key, &[]).is_err());
        assert!(sign(&key, &[ids[0].clone(), ids[0].clone()]).is_err());
        assert!(sign(&key, &vec![ids[0].clone(); 129]).is_err());
        Ok(())
    }
}
