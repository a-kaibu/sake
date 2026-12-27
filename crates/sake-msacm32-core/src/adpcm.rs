//! ADPCM の復号と圧縮 (imaadp32.acm と msadp32.acm)。決まりは全て Windows 実機 (guest/acmadpcm.golden と guest/acmpack.golden) で測った。
//!
//! ブロックの頭がチャンネルごとの始めの状態を持ち、続く 4 ビットの差分を順に足す。二つのチャンネルの標本は交互に並べる。どの計算も
//! 32 ビットで回り込み、標本は 16 ビットに収める。頭が壊れた (表に無い番号の) ブロックは [`None`]。
//! 圧縮は、復号と同じ状態を進めながら、標本に近い差分を選ぶ。

mod decode;
pub use self::decode::{ima, ms};
mod pack;
pub use self::pack::{Strides, pack_ima, pack_ms};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// IMA ADPCM の歩幅。
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337,
    371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484,
    7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Microsoft ADPCM の、差分ごとの歩幅の倍率 (256 が 1 倍)。
const ADAPTS: [i32; 16] = [230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230];

/// Microsoft ADPCM の標準の係数の組 (一つ前と二つ前の標本の倍率。256 が 1 倍)。
pub const PAIRS: [(i16, i16); 7] = [(256, 0), (512, -256), (0, 0), (192, 64), (240, 0), (460, -208), (392, -232)];

/// Microsoft ADPCM の実時間の圧縮が使う係数の組の番号と、ブロックの始めの歩幅。
const QUICK_PAIR: u8 = 1;
const QUICK_DELTA: i16 = 128;

/// Microsoft ADPCM の圧縮の、ブロックの頭の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Care {
    /// 決まった係数と歩幅を使う (実時間)。
    #[save(1)]
    Quick,
    /// 全ての係数で圧縮して、最も誤差の小さいものを選ぶ (ACM_STREAMOPENF_NONREALTIME)。
    #[save(2)]
    Best,
}

/// `value` を 16 ビットに収める。
///
/// # 契約
/// - 後: 16 ビットに表せれば同じ値、他は近い方の端 @kani(acm_adpcm_narrow)
fn narrow(value: i32) -> i16 {
    let [low, high, _, _] = value.clamp(-32768, 32767).to_le_bytes();
    i16::from_le_bytes([low, high])
}

/// バイトの上と下の 4 ビット。
///
/// # 契約
/// - 後: (上の 4 ビット, 下の 4 ビット) @kani(acm_adpcm_narrow)
#[flux_rs::spec(fn(u8) -> (u8{v: v <= 15}, u8{v: v <= 15}))]
const fn nibbles(byte: u8) -> (u8, u8) {
    (byte / 16, byte % 16)
}

/// IMA ADPCM の一つのチャンネルの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ima {
    /// 今の標本。
    level: i16,
    /// 歩幅の番号。
    index: u8,
}

impl Ima {
    /// ブロックの頭の 4 バイト `[標本の下, 標本の上, 歩幅の番号, 使わない]` から。
    ///
    /// # 契約
    /// - 拒む: 番号が歩幅の表の外なら `None`
    /// - 後: 頭の標本と番号 @kani(acm_ima_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(head: [u8; 4]) -> Option<Ima> {
        let [low, high, index, _] = head;
        if index > 88 {
            return None;
        }
        Some(Ima { level: i16::from_le_bytes([low, high]), index })
    }

    /// 差分 `nibble` を足した次の標本。
    ///
    /// # 契約
    /// - 後: 歩幅の 1/8 と、下の 3 ビットの立つ 1・1/2・1/4 の和を、最上位が立てば引き、他は足して 16 ビットに収めた標本 @kani(acm_ima_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u8) -> i16)]
    pub fn next(&mut self, nibble: u8) -> i16 {
        let step = STEPS.get(usize::from(self.index)).copied().absent(Absent::PastEnd, 0);
        let mut change = step / 8;
        if nibble & 4 != 0 {
            change = change.saturating_add(step);
        }
        if nibble & 2 != 0 {
            change = change.saturating_add(step / 2);
        }
        if nibble & 1 != 0 {
            change = change.saturating_add(step / 4);
        }
        let level = i32::from(self.level);
        self.level = narrow(if nibble & 8 != 0 { level.saturating_sub(change) } else { level.saturating_add(change) });
        let grown = match nibble & 7 {
            4 => self.index.saturating_add(2),
            5 => self.index.saturating_add(4),
            6 => self.index.saturating_add(6),
            7 => self.index.saturating_add(8),
            _ => self.index.saturating_sub(1),
        };
        self.index = if grown > 88 { 88 } else { grown };
        self.level
    }
}

impl Ima {
    /// 標本 `level` に最も近づける差分。状態もその差分で進める。
    ///
    /// # 契約
    /// - 後: 差の大きさから歩幅・その 1/2・その 1/4 を順に引けるだけ引いた 3 ビットと、負なら最上位 @kani(acm_ima_pack) @test(sake::guests acmpack::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, i16) -> u8)]
    fn pack(&mut self, level: i16) -> u8 {
        let change = i32::from(level).saturating_sub(i32::from(self.level));
        let mut left = change.saturating_abs();
        let mut step = STEPS.get(usize::from(self.index)).copied().absent(Absent::PastEnd, 0);
        let mut code = if change < 0 { 8 } else { 0 };
        for bit in [4, 2, 1] {
            if left >= step {
                code |= bit;
                left = left.saturating_sub(step);
            }
            step /= 2;
        }
        self.next(code);
        code
    }

    /// ブロックの頭の 4 バイト。
    ///
    /// # 契約
    /// - 後: [`Ima::new`] が同じ状態に戻すバイト @kani(acm_ima_pack)
    const fn head(self) -> [u8; 4] {
        let [low, high] = self.level.to_le_bytes();
        [low, high, self.index, 0]
    }
}

/// Microsoft ADPCM の一つのチャンネルの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ms {
    /// 係数の組。
    pair: (i16, i16),
    /// 歩幅。
    delta: i32,
    /// 一つ前の標本。
    last: i16,
    /// 二つ前の標本。
    before: i16,
}

/// Microsoft の ADPCM のブロックの頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// 係数の番号。
    pub pair: u8,
    /// 始めの歩幅。
    pub delta: i16,
    /// 一つ前の標本。
    pub last: i16,
    /// 二つ前の標本。
    pub before: i16,
}

impl Ms {
    /// 圧縮するブロックの、係数の組 `pair` に合う始めの歩幅。
    ///
    /// # 契約
    /// - 拒む: 係数の番号が表の外なら `None`
    /// - 後: 三つ目から五つ目までの標本 `next` と、その前の二つから見込んだ値との差の大きさの和の 1/12。16 に満たなければ 16 @kani(acm_ms_first_delta) @test(sake::guests acmmode::the_default_host_matches_windows)
    fn first_delta(pair: u8, [before, last]: [i16; 2], next: [i16; 3]) -> Option<i16> {
        let mut state = Ms::new(Start { pair, delta: 0, last, before })?;
        let mut total = 0i32;
        for level in next {
            total = total.wrapping_add(state.expected().wrapping_sub(i32::from(level)).wrapping_abs());
            state = Ms { last: level, before: state.last, ..state };
        }
        let [low, high, ..] = (total / 12).max(16).to_le_bytes();
        Some(i16::from_le_bytes([low, high]))
    }

    /// 標本 `level` に最も近づける差分。状態もその差分で進める。
    ///
    /// # 契約
    /// - 後: 見込みとの差を歩幅で割り、0 の方へ切り捨てて符号つきの 4 ビットに収めた差分 @kani(acm_ms_pack) @test(sake::guests acmpack::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, i16) -> u8)]
    fn pack(&mut self, level: i16) -> u8 {
        let error = i32::from(level).wrapping_sub(self.expected());
        let code = error.checked_div(self.delta).absent(Absent::DividedByZero, 0).clamp(-8, 7);
        let [low, ..] = code.to_le_bytes();
        self.next(low % 16);
        low % 16
    }

    /// 前の二つの標本から見込む次の標本。
    ///
    /// # 契約
    /// - 後: 係数を掛けた和の 1/256 @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    fn expected(&self) -> i32 {
        let (near, far) = self.pair;
        i32::from(self.last).wrapping_mul(i32::from(near)).wrapping_add(i32::from(self.before).wrapping_mul(i32::from(far))) >> 8
    }

    /// ブロックの頭から。
    ///
    /// # 契約
    /// - 拒む: 係数の番号が表の外なら `None`
    /// - 後: 頭の値の状態 @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[must_use]
    pub fn new(start: Start) -> Option<Ms> {
        let Start { pair, delta, last, before } = start;
        Some(Ms { pair: *PAIRS.get(usize::from(pair))?, delta: i32::from(delta), last, before })
    }

    /// 差分 `nibble` を足した次の標本。
    ///
    /// # 契約
    /// - 後: 前の二つの標本に係数を掛けた和の 1/256 に、符号つきの差分と歩幅の積を足して 16 ビットに収めた標本。歩幅は差分ごとの倍率を掛けた 16 以上の値になる @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u8) -> i16)]
    pub fn next(&mut self, nibble: u8) -> i16 {
        let code = nibble % 16;
        let signed = if code > 7 { i32::from(code).saturating_sub(16) } else { i32::from(code) };
        let level = narrow(self.expected().wrapping_add(signed.wrapping_mul(self.delta)));
        self.before = self.last;
        self.last = level;
        let adapt = ADAPTS.get(usize::from(code)).copied().absent(Absent::PastEnd, 0);
        self.delta = (adapt.wrapping_mul(self.delta) >> 8).max(16);
        level
    }
}
