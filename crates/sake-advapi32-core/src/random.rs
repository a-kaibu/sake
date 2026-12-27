//! ゲストに渡す乱数の並び。実行ごとに同じ値になるように、番号の SHA-1 を塊にして並べる。
//!
//! 使い手ごとに番号の始まりを分けるので、ある関数の呼び出しは他の使い手の値を動かさない。使った塊の数は呼び手が持つ。

use sha1::{Digest as _, Sha1};

/// 乱数の並びの使い手。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    /// CryptoAPI (CryptGenRandom・RtlGenRandom・鍵の生成)。
    CryptoApi,
    /// bcrypt。
    Cng,
    /// ncrypt。
    KeyStorage,
    /// bcryptprimitives (ProcessPrng)。
    Primitives,
}

impl Stream {
    /// この使い手の初めの番号。
    const fn first(self) -> u64 {
        match self {
            Stream::CryptoApi => 0,
            Stream::KeyStorage => 1 << 61,
            Stream::Cng => 1 << 62,
            Stream::Primitives => 1 << 63,
        }
    }

    /// この並びの `used` 個を使った後の `length` バイト。
    ///
    /// # 契約
    /// - 後: 使い手の始まりに `used` を足した番号からの塊の初めの `length` バイトと、使った後の塊の数 @test(a_stream_continues_where_it_stopped)
    #[must_use]
    pub fn draw(self, used: u64, length: usize) -> Drawn {
        let mut bytes = vec![0u8; length];
        let used = self.fill(used, &mut bytes);
        Drawn { bytes, used }
    }

    /// この並びの `used` 個を使った後の、鍵や暗号化の種。
    ///
    /// # 契約
    /// - 後: [`Stream::draw`] の 32 バイトと同じ値と使った後の塊の数 @test(a_stream_continues_where_it_stopped)
    #[must_use]
    pub fn seed(self, used: u64) -> Seed {
        let mut bytes = [0u8; 32];
        let used = self.fill(used, &mut bytes);
        Seed { bytes, used }
    }

    /// `used` 個を使った後の塊で `bytes` を埋め、使った後の塊の数を返す。
    fn fill(self, mut used: u64, bytes: &mut [u8]) -> u64 {
        for chunk in bytes.chunks_mut(size_of::<Block>()) {
            chunk.iter_mut().zip(self.block(used)).for_each(|(byte, random)| *byte = random);
            used = used.wrapping_add(1);
        }
        used
    }

    fn block(self, serial: u64) -> Block {
        Sha1::digest(self.first().wrapping_add(serial).to_le_bytes()).into()
    }
}

/// 乱数の塊 (SHA-1 の値)。
type Block = [u8; 20];

/// 並びから取り出したバイト。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// 取り出したもの。
    pub bytes: Vec<u8>,
    /// 使った後の塊の数。
    pub used: u64,
}

/// 並びから取り出した種。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seed {
    /// 種。
    pub bytes: [u8; 32],
    /// 使った後の塊の数。
    pub used: u64,
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Stream;

    fn stream() -> impl Strategy<Value = Stream> {
        prop::sample::select(vec![Stream::CryptoApi, Stream::Cng, Stream::KeyStorage, Stream::Primitives])
    }

    proptest! {
        #[test]
        fn a_stream_continues_where_it_stopped(stream in stream(), used in 0..1_000_000_u64, first in 0..5_usize, second in 0..70_usize) {
            let head = stream.draw(used, first.saturating_mul(20));
            let tail = stream.draw(head.used, second);
            let whole = stream.draw(used, first.saturating_mul(20).saturating_add(second));
            prop_assert_eq!(&whole.bytes, &[head.bytes, tail.bytes].concat());
            prop_assert_eq!(whole.used, tail.used);
            let seed = stream.seed(used);
            let drawn = stream.draw(used, 32);
            prop_assert_eq!(seed.bytes.as_slice(), drawn.bytes.as_slice());
            prop_assert_eq!(seed.used, drawn.used);
        }

        #[test]
        fn streams_differ(left in stream(), right in stream(), used in 0..1_000_000_u64) {
            prop_assert_eq!(left.draw(used, 20) == right.draw(used, 20), left == right);
        }
    }
}
