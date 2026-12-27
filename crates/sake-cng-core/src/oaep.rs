//! RSA の詰め物 OAEP (PKCS #1 v2.2 の 7.1)。札は任意のバイト列 (`rsa` crate の OAEP は UTF-8 の札しか受けない)。

use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::Hash;

/// `parts` を並べたもののハッシュ。
fn digest(hash: Hash, parts: &[&[u8]]) -> Vec<u8> {
    fn run<D: Digest>(parts: &[&[u8]]) -> Vec<u8> {
        let mut state = D::new();
        for part in parts {
            state.update(part);
        }
        state.finalize().to_vec()
    }
    match hash {
        Hash::Md5 => run::<Md5>(parts),
        Hash::Sha1 => run::<Sha1>(parts),
        Hash::Sha256 => run::<Sha256>(parts),
        Hash::Sha384 => run::<Sha384>(parts),
        Hash::Sha512 => run::<Sha512>(parts),
    }
}

/// `target` に、`seed` から作る覆い (MGF1) を排他的論理和で重ねる。
fn masked(hash: Hash, target: &mut [u8], seed: &[u8]) {
    for (counter, chunk) in (0_u32..).zip(target.chunks_mut(hash.size())) {
        let mask = digest(hash, &[seed, &counter.to_be_bytes()]);
        for (byte, mask) in chunk.iter_mut().zip(mask) {
            *byte ^= mask;
        }
    }
}

/// 詰めて入る中身の長さの上限。`size` バイトの法に詰め物も入らなければ `None`。
#[must_use]
pub fn capacity(hash: Hash, size: usize) -> Option<usize> {
    size.checked_sub(hash.size().checked_mul(2)?.checked_add(2)?)
}

/// 札。
#[derive(Debug, Clone, Copy)]
pub struct Label<'a> {
    /// ハッシュ。
    pub hash: Hash,
    /// 札のバイト列。
    pub label: &'a [u8],
}

impl Label<'_> {
    /// 中身 `data` を `size` バイトに詰める。`seed` の先頭を乱数の種に使う。
    ///
    /// # 契約
    /// - 拒む: 中身が [`capacity`] を超えるか、種がハッシュより短ければ `None`
    /// - 後: 先頭が 0 の `size` バイトで、[`Label::unpadded`] で中身に戻る @test(oaep_returns_the_data)
    #[must_use]
    pub fn padded(&self, data: &[u8], size: usize, seed: &[u8]) -> Option<Vec<u8>> {
        let room = capacity(self.hash, size)?.checked_sub(data.len())?;
        let mut seed = seed.get(..self.hash.size())?.to_vec();
        let mut block = digest(self.hash, &[self.label]);
        block.resize(block.len().checked_add(room)?, 0);
        block.push(1);
        block.extend_from_slice(data);
        masked(self.hash, &mut block, &seed);
        masked(self.hash, &mut seed, &block);
        Some([&[0_u8][..], &seed, &block].concat())
    }

    /// 詰めたもの `message` の中身。
    ///
    /// # 契約
    /// - 拒む: 詰め方、ハッシュ、札のどれかが違えば `None`
    /// - 後: 詰めた中身 @test(oaep_returns_the_data)
    #[must_use]
    pub fn unpadded(&self, message: &[u8]) -> Option<Vec<u8>> {
        let (&first, rest) = message.split_first()?;
        let (seed, block) = rest.split_at_checked(self.hash.size())?;
        let (mut seed, mut block) = (seed.to_vec(), block.to_vec());
        masked(self.hash, &mut seed, &block);
        masked(self.hash, &mut block, &seed);
        let (label, rest) = block.split_at_checked(self.hash.size())?;
        let at = rest.iter().position(|&byte| byte != 0)?;
        let (_, found) = rest.split_at_checked(at)?;
        let (&mark, data) = found.split_first()?;
        (first == 0 && mark == 1 && label == digest(self.hash, &[self.label])).then(|| data.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Label, capacity};
    use crate::Hash;

    proptest! {
        #[test]
        fn oaep_returns_the_data(
            hash in prop::sample::select(vec![Hash::Md5, Hash::Sha1, Hash::Sha256, Hash::Sha384]),
            label in prop::collection::vec(any::<u8>(), 0..40),
            data in prop::collection::vec(any::<u8>(), 0..100),
            seed in prop::collection::vec(any::<u8>(), 64),
        ) {
            let size = 256;
            let oaep = Label { hash, label: &label };
            let fits = capacity(hash, size).is_some_and(|room| data.len() <= room);
            let Some(padded) = oaep.padded(&data, size, &seed) else {
                prop_assert!(!fits);
                return Ok(());
            };
            prop_assert!(fits);
            prop_assert_eq!(padded.len(), size);
            prop_assert_eq!(oaep.unpadded(&padded), Some(data));
            let other: Vec<u8> = label.iter().copied().chain([0]).collect();
            prop_assert_eq!(Label { hash, label: &other }.unpadded(&padded), None);
        }
    }
}
