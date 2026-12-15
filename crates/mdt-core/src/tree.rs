//! RFC 9162 §2.1 Merkle tree of raw file IDs. In a sparse proof, each skipped
//! subtree is represented by one digest, emitted in left-to-right order.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

pub(crate) type Hash = [u8; 32];
pub(crate) const MAX: usize = 128;

pub(crate) fn all(n: usize) -> u128 {
    debug_assert!((1..=MAX).contains(&n));
    u128::MAX >> (MAX - n)
}

pub(crate) struct Tree {
    pub root: Hash,
    // Hidden subtrees and leaves have no children.
    children: Option<Box<[Tree; 2]>>,
}

fn split(n: usize, mask: u128) -> (usize, u128, u128) {
    let k = n.next_power_of_two() / 2;
    (k, mask & all(k), mask >> k)
}

impl Tree {
    pub fn parse(n: usize, mask: u128, ids: &[Hash], mut witness: &[u8]) -> Result<Self> {
        ensure!(
            (1..=MAX).contains(&n) && mask != 0 && mask & !all(n) == 0,
            "Invalid selection"
        );
        ensure!(
            mask.count_ones() as usize == ids.len(),
            "Wrong document count"
        );
        let tree = Self::read(n, mask, ids, &mut witness)?;
        ensure!(witness.is_empty(), "Unused subtree hashes");
        Ok(tree)
    }

    fn read(n: usize, mask: u128, ids: &[Hash], witness: &mut &[u8]) -> Result<Self> {
        if mask == 0 {
            let (digest, rest) = witness
                .split_first_chunk::<32>()
                .context("Missing subtree")?;
            *witness = rest;
            return Ok(Self {
                root: *digest,
                children: None,
            });
        }
        if n == 1 {
            let root = Sha256::new()
                .chain_update([0])
                .chain_update(ids[0])
                .finalize()
                .into();
            return Ok(Self {
                root,
                children: None,
            });
        }
        let (k, lm, rm) = split(n, mask);
        let (left, right) = ids.split_at(lm.count_ones() as usize);
        let a = Self::read(k, lm, left, witness)?;
        let b = Self::read(n - k, rm, right, witness)?;
        let root = Sha256::new()
            .chain_update([1])
            .chain_update(a.root)
            .chain_update(b.root)
            .finalize()
            .into();
        Ok(Self {
            root,
            children: Some(Box::new([a, b])),
        })
    }

    /// Combine independently verified paths, filling only missing subtrees.
    pub fn merge(&mut self, other: Self) -> Result<()> {
        ensure!(self.root == other.root, "Conflicting subtree");
        if let Some(children) = other.children {
            if let Some(existing) = &mut self.children {
                for (current, incoming) in existing.iter_mut().zip(*children) {
                    current.merge(incoming)?;
                }
            } else {
                self.children = Some(children);
            }
        }
        Ok(())
    }

    pub fn witness(&self, n: usize, mask: u128, out: &mut Vec<u8>) -> Result<()> {
        if mask == 0 {
            out.extend(self.root);
        } else if n > 1 {
            let children = self.children.as_ref().context("Incomplete proof")?;
            let (k, lm, rm) = split(n, mask);
            children[0].witness(k, lm, out)?;
            children[1].witness(n - k, rm, out)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_small_subsets_round_trip() -> Result<()> {
        for n in 1..=9 {
            let ids: Vec<_> = (0..n).map(|i| [i as u8; 32]).collect();
            let tree = Tree::parse(n, all(n), &ids, &[])?;
            if n == 3 {
                assert_eq!(
                    hex::encode(tree.root),
                    "ba8d94b7fbcecae7b81c4c80574fe24734a6917bf9c1ecd66ff3e0c34ead4620"
                );
            }
            for mask in 1..=all(n) {
                let selected: Vec<_> = ids
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1 << i) != 0)
                    .map(|(_, id)| *id)
                    .collect();
                let mut bytes = Vec::new();
                tree.witness(n, mask, &mut bytes)?;
                let sparse = Tree::parse(n, mask, &selected, &bytes)?;
                assert_eq!(sparse.root, tree.root);
                for i in 0..n {
                    if mask & (1 << i) != 0 {
                        let mut path = Vec::new();
                        sparse.witness(n, 1 << i, &mut path)?;
                        assert_eq!(Tree::parse(n, 1 << i, &ids[i..=i], &path)?.root, tree.root);
                    }
                }
            }
        }
        Ok(())
    }
}
