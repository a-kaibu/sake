//! 途中まで取ったハッシュと HMAC。続きを保存できるように、途中の語と端数を自分で持つ。

use sake_save::Save;
use sha2::digest::generic_array::GenericArray;

use crate::Hash;

/// MD5・SHA-1・SHA-256 のブロックのバイト数。
const SHORT: usize = 64;
/// SHA-384・SHA-512 のブロックのバイト数。
const LONG: usize = 128;

/// 途中の語。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Words {
    #[save(1)]
    Md5(#[save(1)] [u32; 4]),
    #[save(2)]
    Sha1(#[save(1)] [u32; 5]),
    #[save(3)]
    Sha256(#[save(1)] [u32; 8]),
    /// SHA-384 と SHA-512 (語の動きは同じで、始まりと答えの長さが違う)。二つ目はどちらか。
    #[save(4)]
    Wide(#[save(1)] [u64; 8], #[save(2)] Hash),
}

impl Words {
    /// ブロックのバイト数。
    const fn block(&self) -> usize {
        match self {
            Words::Md5(_) | Words::Sha1(_) | Words::Sha256(_) => SHORT,
            Words::Wide(..) => LONG,
        }
    }

    /// `data` の始めから続くブロックを全て足し、足したバイト数を返す。
    fn absorb(&mut self, data: &[u8]) -> usize {
        match self {
            Words::Md5(state) => {
                let blocks = data.as_chunks::<SHORT>().0;
                for block in blocks {
                    md5(state, block);
                }
                blocks.as_flattened().len()
            }
            Words::Sha1(state) => {
                let blocks = data.as_chunks::<SHORT>().0;
                for block in blocks {
                    sha1::compress(state, &[(*block).into()]);
                }
                blocks.as_flattened().len()
            }
            Words::Sha256(state) => {
                let blocks = data.as_chunks::<SHORT>().0;
                for block in blocks {
                    sha2::compress256(state, &[GenericArray::from(*block)]);
                }
                blocks.as_flattened().len()
            }
            Words::Wide(state, _) => {
                let blocks = data.as_chunks::<LONG>().0;
                for block in blocks {
                    sha2::compress512(state, &[GenericArray::from(*block)]);
                }
                blocks.as_flattened().len()
            }
        }
    }
}

/// データを足している途中のハッシュ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
#[save(valid = |running: &Running| running.rest.len() < running.words.block())]
pub struct Running {
    #[save(1)]
    words: Words,
    /// 足したバイト数。
    #[save(2)]
    len: u64,
    /// まだブロックになっていない端数。
    #[save(3)]
    rest: Vec<u8>,
}

impl Running {
    /// 種類 `hash` の空のハッシュ。
    #[must_use]
    pub const fn new(hash: Hash) -> Running {
        let words = match hash {
            Hash::Md5 => Words::Md5([0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476]),
            Hash::Sha1 => Words::Sha1([0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0]),
            Hash::Sha256 => Words::Sha256([0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a, 0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19]),
            Hash::Sha384 => Words::Wide([
                0xcbbb_9d5d_c105_9ed8, 0x629a_292a_367c_d507, 0x9159_015a_3070_dd17, 0x152f_ecd8_f70e_5939,
                0x6733_2667_ffc0_0b31, 0x8eb4_4a87_6858_1511, 0xdb0c_2e0d_64f9_8fa7, 0x47b5_481d_befa_4fa4,
            ], Hash::Sha384),
            Hash::Sha512 => Words::Wide([
                0x6a09_e667_f3bc_c908, 0xbb67_ae85_84ca_a73b, 0x3c6e_f372_fe94_f82b, 0xa54f_f53a_5f1d_36f1,
                0x510e_527f_ade6_82d1, 0x9b05_688c_2b3e_6c1f, 0x1f83_d9ab_fb41_bd6b, 0x5be0_cd19_137e_2179,
            ], Hash::Sha512),
        };
        Running { words, len: 0, rest: Vec::new() }
    }

    /// `bytes` を足す。
    ///
    /// # 契約
    /// - 後: 今までのデータの後に `bytes` を続けたハッシュ @test(any_cut_gives_the_known_digest)
    /// - 変える: self
    pub fn add(&mut self, bytes: &[u8]) {
        self.len = self.len.wrapping_add(sake_num::len64(bytes.len()));
        self.rest.extend_from_slice(bytes);
        let used = self.words.absorb(&self.rest);
        self.rest.drain(..used);
    }

    /// 足したデータのハッシュ。
    ///
    /// # 契約
    /// - 後: 1 のビット、0、ビット数の順に詰めて、ブロックを終えた語のバイト列 (SHA-384 は始めの 48 バイト) @test(any_cut_gives_the_known_digest)
    #[must_use]
    pub fn value(mut self) -> Vec<u8> {
        let bits = u128::from(self.len).wrapping_mul(8);
        let short = self.len.wrapping_mul(8);
        let block = self.words.block();
        let field = block / 8;
        self.add(&[0x80]);
        let filled = self.rest.len().saturating_add(field);
        let zeros = filled.next_multiple_of(block).saturating_sub(filled);
        self.add(&vec![0; zeros]);
        match self.words {
            Words::Md5(_) => self.add(&short.to_le_bytes()),
            Words::Sha1(_) | Words::Sha256(_) => self.add(&short.to_be_bytes()),
            Words::Wide(..) => self.add(&bits.to_be_bytes()),
        }
        match self.words {
            Words::Md5(words) => words.map(u32::to_le_bytes).concat(),
            Words::Sha1(words) => words.map(u32::to_be_bytes).concat(),
            Words::Sha256(words) => words.map(u32::to_be_bytes).concat(),
            Words::Wide(words, hash) => {
                let answer = if hash == Hash::Sha384 { 6 } else { 8 };
                words.map(u64::to_be_bytes).iter().take(answer).flatten().copied().collect()
            }
        }
    }

    /// HMAC (RFC 2104) の内と外の始まり。
    ///
    /// # 契約
    /// - 後: 内は鍵と ipad のブロックを、外は鍵と opad のブロックを足した所。ブロックより長い鍵は先にハッシュを取る @test(hmac_is_the_two_pass_digest)
    #[must_use]
    pub fn keyed(hash: Hash, key: &[u8]) -> (Running, Running) {
        let empty = Running::new(hash);
        let block = empty.words.block();
        let mut padded = key.to_vec();
        if padded.len() > block {
            let mut long = empty.clone();
            long.add(key);
            padded = long.value();
        }
        padded.resize(block, 0);
        let with = |pad: u8| {
            let mut running = empty.clone();
            running.add(&padded.iter().map(|byte| byte ^ pad).collect::<Vec<u8>>());
            running
        };
        (with(0x36), with(0x5c))
    }
}

/// 段ごとの定数 (RFC 1321 の T)。
const SINES: [u32; 64] = [
    0xd76a_a478, 0xe8c7_b756, 0x2420_70db, 0xc1bd_ceee, 0xf57c_0faf, 0x4787_c62a, 0xa830_4613, 0xfd46_9501,
    0x6980_98d8, 0x8b44_f7af, 0xffff_5bb1, 0x895c_d7be, 0x6b90_1122, 0xfd98_7193, 0xa679_438e, 0x49b4_0821,
    0xf61e_2562, 0xc040_b340, 0x265e_5a51, 0xe9b6_c7aa, 0xd62f_105d, 0x0244_1453, 0xd8a1_e681, 0xe7d3_fbc8,
    0x21e1_cde6, 0xc337_07d6, 0xf4d5_0d87, 0x455a_14ed, 0xa9e3_e905, 0xfcef_a3f8, 0x676f_02d9, 0x8d2a_4c8a,
    0xfffa_3942, 0x8771_f681, 0x6d9d_6122, 0xfde5_380c, 0xa4be_ea44, 0x4bde_cfa9, 0xf6bb_4b60, 0xbebf_bc70,
    0x289b_7ec6, 0xeaa1_27fa, 0xd4ef_3085, 0x0488_1d05, 0xd9d4_d039, 0xe6db_99e5, 0x1fa2_7cf8, 0xc4ac_5665,
    0xf429_2244, 0x432a_ff97, 0xab94_23a7, 0xfc93_a039, 0x655b_59c3, 0x8f0c_cc92, 0xffef_f47d, 0x8584_5dd1,
    0x6fa8_7e4f, 0xfe2c_e6e0, 0xa301_4314, 0x4e08_11a1, 0xf753_7e82, 0xbd3a_f235, 0x2ad7_d2bb, 0xeb86_d391,
];
/// 回ごとの、四つの段の回すビット数。
const TURNS: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];

/// 段ごとに語を取る順の、始まりと歩幅。
const ORDER: [(usize, usize); 4] = [(0, 1), (1, 5), (5, 3), (0, 7)];

/// MD5 のブロック一つ (RFC 1321 の 3.4)。
///
/// # 契約
/// - 後: ブロックを足した語 @test(any_cut_gives_the_known_digest)
/// - 変える: state
///
/// 篩型で絞らない: バイトはどの値でも (混ぜるだけ)
#[flux_rs::spec(fn(&mut [u32; 4], &[u8; 64]))]
fn md5(state: &mut [u32; 4], block: &[u8; 64]) {
    let words = block.as_chunks::<4>().0;
    let [mut a, mut b, mut c, mut d] = *state;
    let turns = TURNS.iter().flat_map(|round| round.iter().cycle().take(16));
    // 段ごとの語の順 (始まりと歩幅): step、5 * step + 1、3 * step + 5、7 * step を 16 で割った余り。
    let order = ORDER.iter().flat_map(|&(start, by)| words.iter().cycle().skip(start).step_by(by).take(16));
    for (((step, sine), turn), word) in SINES.iter().enumerate().zip(turns).zip(order) {
        let mixed = match step / 16 {
            0 => (b & c) | (!b & d),
            1 => (d & b) | (!d & c),
            2 => b ^ c ^ d,
            _ => c ^ (b | !d),
        };
        let word = u32::from_le_bytes(*word);
        let sum = a.wrapping_add(mixed).wrapping_add(*sine).wrapping_add(word);
        (a, d, c, b) = (d, c, b, b.wrapping_add(sum.rotate_left(*turn)));
    }
    let [a0, b0, c0, d0] = *state;
    *state = [a0.wrapping_add(a), b0.wrapping_add(b), c0.wrapping_add(c), d0.wrapping_add(d)];
}

#[cfg(test)]
mod tests {
    use super::Running;
    use crate::Hash;
    use proptest::prelude::*;
    use sha2::Digest;

    /// 別の実装 (md-5・sha1・sha2 の crate) のハッシュ。
    fn known(hash: Hash, data: &[u8]) -> Vec<u8> {
        match hash {
            Hash::Md5 => md5::Md5::digest(data).to_vec(),
            Hash::Sha1 => sha1::Sha1::digest(data).to_vec(),
            Hash::Sha256 => sha2::Sha256::digest(data).to_vec(),
            Hash::Sha384 => sha2::Sha384::digest(data).to_vec(),
            Hash::Sha512 => sha2::Sha512::digest(data).to_vec(),
        }
    }

    const ALL: [Hash; 5] = [Hash::Md5, Hash::Sha1, Hash::Sha256, Hash::Sha384, Hash::Sha512];

    proptest! {
        /// どこで切って足しても、切れ目で保存して読んでも、別の実装と同じハッシュになる。
        #[test]
        fn any_cut_gives_the_known_digest(pieces in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..150), 0..6)) {
            let whole = pieces.concat();
            for hash in ALL {
                let mut running = Running::new(hash);
                for piece in &pieces {
                    running.add(piece);
                    running = sake_save::read(&sake_save::write(&running)).unwrap();
                }
                prop_assert_eq!(running.value(), known(hash, &whole));
            }
        }

        /// HMAC は H((鍵 ^ opad) || H((鍵 ^ ipad) || データ))。
        #[test]
        fn hmac_is_the_two_pass_digest(key in prop::collection::vec(any::<u8>(), 0..200), data in prop::collection::vec(any::<u8>(), 0..150)) {
            for hash in ALL {
                let block = if matches!(hash, Hash::Sha384 | Hash::Sha512) { 128 } else { 64 };
                let mut padded = if key.len() > block { known(hash, &key) } else { key.clone() };
                padded.resize(block, 0);
                let pad = |byte: u8| padded.iter().map(|at| at ^ byte).collect::<Vec<u8>>();
                let expected = known(hash, &[pad(0x5c), known(hash, &[pad(0x36), data.clone()].concat())].concat());
                let (mut inner, mut outer) = Running::keyed(hash, &key);
                inner.add(&data);
                outer.add(&inner.value());
                prop_assert_eq!(outer.value(), expected);
            }
        }
    }
}
