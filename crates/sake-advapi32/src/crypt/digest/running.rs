//! 途中まで取ったハッシュ。続きを保存できるように、途中の語と端数を自分で持つ。

use sake_save::Save;

use super::Algorithm;

/// ブロックのバイト数。
const BLOCK: usize = 64;

/// 途中の語。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Words {
    #[save(1)]
    Md5(#[save(1)] [u32; 4]),
    #[save(2)]
    Sha1(#[save(1)] [u32; 5]),
}

impl Words {
    /// ブロックを一つ足す。
    fn block(&mut self, block: &[u8; BLOCK]) {
        match self {
            Words::Md5(state) => md5(state, block),
            Words::Sha1(state) => sha1::compress(state, &[(*block).into()]),
        }
    }
}

/// データを足している途中のハッシュ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
#[save(valid = |running: &Running| running.rest.len() < BLOCK)]
pub(super) struct Running {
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
    /// 種類 `algorithm` の空のハッシュ。
    pub(super) const fn new(algorithm: Algorithm) -> Running {
        let words = match algorithm {
            Algorithm::Md5 => Words::Md5([0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476]),
            Algorithm::Sha1 => Words::Sha1([0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0]),
        };
        Running { words, len: 0, rest: Vec::new() }
    }

    /// `bytes` を足す。
    ///
    /// # 契約
    /// - 後: 今までのデータの後に `bytes` を続けたハッシュ @test(any_cut_gives_the_known_digest)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(super) fn add(&mut self, bytes: &[u8]) {
        self.len = self.len.wrapping_add(sake::guest::len64(bytes.len()));
        let short = BLOCK.saturating_sub(self.rest.len()).min(bytes.len());
        let (head, tail) = bytes.split_at(short);
        self.rest.extend_from_slice(head);
        let Some(first) = self.rest.first_chunk::<BLOCK>() else { return };
        self.words.block(first);
        let (blocks, rest) = tail.as_chunks::<BLOCK>();
        for block in blocks {
            self.words.block(block);
        }
        self.rest = rest.to_vec();
    }

    /// 足したデータのハッシュ。
    ///
    /// # 契約
    /// - 後: 1 のビット、0、ビット数の順に詰めて、ブロックを終えた語のバイト列 @test(any_cut_gives_the_known_digest)
    pub(super) fn value(mut self) -> Vec<u8> {
        let bits = self.len.wrapping_mul(8);
        self.add(&[0x80]);
        let zeros = BLOCK.wrapping_add(BLOCK - 8).wrapping_sub(self.rest.len()) % BLOCK;
        self.add([0; BLOCK].split_at(zeros).0);
        self.add(&if matches!(self.words, Words::Md5(_)) { bits.to_le_bytes() } else { bits.to_be_bytes() });
        match self.words {
            Words::Md5(words) => words.map(u32::to_le_bytes).concat(),
            Words::Sha1(words) => words.map(u32::to_be_bytes).concat(),
        }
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
    use super::{Algorithm, Running};
    use md5::Digest;
    use proptest::prelude::*;

    proptest! {
        /// どこで切って足しても、切れ目で保存して読んでも、別の実装 (md-5 と sha1 の crate) と同じハッシュになる。
        #[test]
        fn any_cut_gives_the_known_digest(pieces in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..150), 0..6)) {
            let whole = pieces.concat();
            for (algorithm, known) in [(Algorithm::Md5, md5::Md5::digest(&whole).to_vec()), (Algorithm::Sha1, sha1::Sha1::digest(&whole).to_vec())] {
                let mut running = Running::new(algorithm);
                for piece in &pieces {
                    running.add(piece);
                    running = sake_save::read(&sake_save::write(&running)).unwrap();
                }
                prop_assert_eq!(running.value(), known);
            }
        }
    }
}
