//! RFC 9162 §2.1, with observation records as the leaf inputs. Proofs are
//! ordered bottom-up. Their direction and length follow from the tree sizes.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

pub(super) type Hash = [u8; 32];

pub(super) fn decode(value: &str) -> Result<Hash> {
    ensure!(
        mdt_core::document::valid_id(value),
        "Invalid witness digest"
    );
    let mut hash = [0; 32];
    hex::decode_to_slice(value, &mut hash)?;
    Ok(hash)
}

pub fn leaf(id: &str, author: &str, observed_at: u64) -> Result<Hash> {
    Ok(Sha256::new()
        .chain_update(b"\0MDT observation v1\0")
        .chain_update(decode(id)?)
        .chain_update(decode(author)?)
        .chain_update(observed_at.to_be_bytes())
        .finalize()
        .into())
}

pub(super) fn branch(left: Hash, right: Hash) -> Hash {
    Sha256::new()
        .chain_update([1])
        .chain_update(left)
        .chain_update(right)
        .finalize()
        .into()
}

/// Largest power of two strictly below n. Requires n >= 2.
pub(super) fn split(n: u64) -> u64 {
    1 << (n - 1).ilog2()
}

fn take(path: &mut &[String]) -> Result<Hash> {
    let (digest, rest) = path.split_first().context("Missing witness sibling")?;
    *path = rest;
    decode(digest)
}

pub fn verify_inclusion(
    leaf: Hash,
    index: u64,
    size: u64,
    mut path: &[String],
    root: &str,
) -> Result<()> {
    fn rebuild(leaf: Hash, i: u64, n: u64, path: &mut &[String]) -> Result<Hash> {
        if n == 1 {
            return Ok(leaf);
        }
        let k = split(n);
        if i < k {
            Ok(branch(rebuild(leaf, i, k, path)?, take(path)?))
        } else {
            let right = rebuild(leaf, i - k, n - k, path)?;
            Ok(branch(take(path)?, right))
        }
    }
    ensure!(
        index < size && path.len() <= 64,
        "Invalid inclusion parameters"
    );
    let actual = rebuild(leaf, index, size, &mut path)?;
    ensure!(
        path.is_empty() && actual == decode(root)?,
        "Invalid inclusion proof"
    );
    Ok(())
}

pub fn verify_consistency(
    from: u64,
    old_root: &str,
    to: u64,
    new_root: &str,
    mut path: &[String],
) -> Result<()> {
    // For a prefix that is a complete left subtree, the old root supplies
    // the starting digest. Otherwise reconstruct both roots independently.
    fn rebuild(m: u64, n: u64, known: Option<Hash>, path: &mut &[String]) -> Result<(Hash, Hash)> {
        if m == n {
            let digest = match known {
                Some(root) => root,
                None => take(path)?,
            };
            return Ok((digest, digest));
        }
        let k = split(n);
        if m <= k {
            let (old, left) = rebuild(m, k, known, path)?;
            Ok((old, branch(left, take(path)?)))
        } else {
            let (prefix, right) = rebuild(m - k, n - k, None, path)?;
            let left = take(path)?;
            Ok((branch(left, prefix), branch(left, right)))
        }
    }
    ensure!(
        from > 0 && from <= to && path.len() <= 65,
        "Invalid consistency parameters"
    );
    let old = decode(old_root)?;
    let actual = rebuild(from, to, Some(old), &mut path)?;
    ensure!(
        path.is_empty() && actual == (old, decode(new_root)?),
        "Inconsistent witness roots"
    );
    Ok(())
}

/// Both proof shapes follow a path to a leaf. For a consistency proof, walk
/// to the *last* leaf of the prefix and stop at its largest complete subtree.
#[cfg(any(feature = "server", test))]
pub(super) enum Request {
    Inclusion(u64),
    Consistency(u64),
}

#[cfg(any(feature = "server", test))]
pub(super) fn proof(
    req: Request,
    size: u64,
    root: impl Fn(u64, u64) -> Result<Hash>,
) -> Result<Vec<String>> {
    let (mut i, consistency) = match req {
        Request::Inclusion(index) => (index, false),
        Request::Consistency(from) => (from.checked_sub(1).context("Empty witness prefix")?, true),
    };
    ensure!(i < size, "Invalid witness proof range");
    let mut path = Vec::new();
    let (mut start, mut n) = (0, size);
    while n > 1 && !(consistency && i == n - 1) {
        let k = split(n);
        if i < k {
            path.push(hex::encode(root(start + k, n - k)?));
            n = k;
        } else {
            path.push(hex::encode(root(start, k)?));
            start += k;
            i -= k;
            n -= k;
        }
    }
    if consistency && start != 0 {
        path.push(hex::encode(root(start, n)?));
    }
    path.reverse();
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(start: u64, n: u64) -> Result<Hash> {
        if n == 1 {
            return leaf(
                &hex::encode([start as u8; 32]),
                &hex::encode([33; 32]),
                1421 + start,
            );
        }
        let k = split(n);
        Ok(branch(root(start, k)?, root(start + k, n - k)?))
    }

    #[test]
    fn all_small_nonempty_prefixes_and_positions() -> Result<()> {
        assert_eq!(
            hex::encode(root(0, 1)?),
            "64e1060daa4ca410a566c6fe7b8e91df627fdc5275491a30a05283c1600e86c9"
        );
        assert_eq!(
            hex::encode(root(0, 3)?),
            "ce93f3d97bd96186a12635619236d056f0b872d137e4ecd0902bfa58cb5fac98"
        );
        for n in 1..=17 {
            let new = hex::encode(root(0, n)?);
            for i in 0..n {
                let digest = root(i, 1)?;
                let mut path = proof(Request::Inclusion(i), n, root)?;
                verify_inclusion(digest, i, n, &path, &new)?;
                assert!(verify_inclusion([0; 32], i, n, &path, &new).is_err());
                path.push(new.clone());
                assert!(verify_inclusion(digest, i, n, &path, &new).is_err());

                let m = i + 1;
                let old = hex::encode(root(0, m)?);
                let mut path = proof(Request::Consistency(m), n, root)?;
                verify_consistency(m, &old, n, &new, &path)?;
                assert!(verify_consistency(m, &hex::encode([0; 32]), n, &new, &path).is_err());
                if path.pop().is_some() {
                    assert!(verify_consistency(m, &old, n, &new, &path).is_err());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn malformed_paths_fail_closed() {
        let h = "ab".repeat(32);
        assert!(verify_inclusion([0; 32], 0, 0, &[], &h).is_err());
        assert!(verify_inclusion([0; 32], 1, 1, &[], &h).is_err());
        assert!(verify_inclusion([0; 32], 0, 2, &["ff".into()], &h).is_err());
        assert!(verify_inclusion([0; 32], 0, u64::MAX, &[], &h).is_err());
        assert!(verify_consistency(0, &h, 1, &h, &[]).is_err());
        assert!(verify_consistency(2, &h, 1, &h, &[]).is_err());
        assert!(verify_consistency(1, &h, 1, &h, std::slice::from_ref(&h)).is_err());
        assert!(verify_consistency(1, &h, 1, &h.to_uppercase(), &[]).is_err());
    }
}
