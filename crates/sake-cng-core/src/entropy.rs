//! 鍵の生成と署名に渡す乱数。呼び出し側の 32 バイトの種から SHA-256 で伸ばすので、同じ種なら同じ鍵と署名になる。

use rsa::rand_core::{CryptoRng, Error, RngCore};
use sha2::{Digest, Sha256};

/// 種から伸ばす乱数。
#[derive(Debug)]
pub(crate) struct Entropy {
    seed: [u8; 32],
    block: u64,
    kept: Vec<u8>,
}

impl Entropy {
    pub(crate) const fn new(seed: [u8; 32]) -> Self {
        Self { seed, block: 0, kept: Vec::new() }
    }
}

impl RngCore for Entropy {
    fn next_u32(&mut self) -> u32 {
        let mut bytes = [0; 4];
        self.fill_bytes(&mut bytes);
        u32::from_le_bytes(bytes)
    }

    fn next_u64(&mut self) -> u64 {
        let mut bytes = [0; 8];
        self.fill_bytes(&mut bytes);
        u64::from_le_bytes(bytes)
    }

    fn fill_bytes(&mut self, out: &mut [u8]) {
        for slot in out {
            *slot = loop {
                if let Some(byte) = self.kept.pop() {
                    break byte;
                }
                let mut hash = Sha256::new();
                hash.update(self.seed);
                hash.update(self.block.to_le_bytes());
                self.kept = hash.finalize().to_vec();
                self.block = self.block.wrapping_add(1);
            };
        }
    }

    fn try_fill_bytes(&mut self, out: &mut [u8]) -> Result<(), Error> {
        self.fill_bytes(out);
        Ok(())
    }
}

impl CryptoRng for Entropy {}
