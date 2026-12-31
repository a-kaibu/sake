//! 形式の色の並び: 各色の位置と幅。

use super::*;

/// 段の役。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lane {
    /// 赤 (凹凸の形式の U)。
    Red,
    /// 緑 (凹凸の形式の V)。
    Green,
    /// 青 (凹凸の形式の W)。
    Blue,
    /// アルファ (凹凸の形式の Q)。
    Alpha,
    /// 明るさ。無い色の全てに入る。
    Luminance,
}

/// 画素の語の中の一つの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Channel {
    /// 役。
    pub(super) lane: Lane,
    /// 一番下の桁。
    pub(super) shift: u32,
    /// 桁の数。
    pub(super) bits: u32,
    /// 符号があるか。
    pub(super) signed: bool,
}

/// 画素の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// 段がどれも符号の無い 8 ビット。
    Bytes(&'static [Channel]),
    /// 他の、段を語に詰めた形式。
    Packed(&'static [Channel]),
    /// DXT1 から DXT5 の、4 × 4 画素の塊。
    Block(Block),
    /// パレットの番号。後ろにアルファのバイトがあれば真。
    Palette(bool),
}

/// 符号の無い段。
///
/// # 契約
/// - 後: 欄をそのまま持つ段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) const fn lane(lane: Lane, shift: u32, bits: u32) -> Channel {
    Channel { lane, shift, bits, signed: false }
}

/// 符号のある段。
///
/// # 契約
/// - 後: 欄をそのまま持つ段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) const fn signed(lane: Lane, shift: u32, bits: u32) -> Channel {
    Channel { lane, shift, bits, signed: true }
}

/// 青・緑・赤のバイトの並び。
pub(super) const BGR: &[Channel] = &[lane(Blue, 0, 8), lane(Green, 8, 8), lane(Red, 16, 8)];

/// 青・緑・赤・アルファのバイトの並び。
pub(super) const BGRA: &[Channel] = &[lane(Blue, 0, 8), lane(Green, 8, 8), lane(Red, 16, 8), lane(Alpha, 24, 8)];

/// 5・5・5 ビットの青・緑・赤。
pub(super) const FIVES: &[Channel] = &[lane(Blue, 0, 5), lane(Green, 5, 5), lane(Red, 10, 5)];

/// 4・4・4 ビットの青・緑・赤。
pub(super) const FOURS: &[Channel] = &[lane(Blue, 0, 4), lane(Green, 4, 4), lane(Red, 8, 4)];

/// 画素のバイトの、小さい端の語。
///
/// # 契約
/// - 後: 八つまでのバイトを下から並べた語 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn little(raw: &[u8]) -> u64 {
    let mut bytes = [0; 8];
    for (byte, value) in bytes.iter_mut().zip(raw) {
        *byte = *value;
    }
    u64::from_le_bytes(bytes)
}

impl Channel {
    /// 語 `word` の中のこの段の割合。
    ///
    /// # 契約
    /// - 後: 符号の無い段は一番大きい値で割った割合、符号のある段は一番大きい値の逆数を掛けて -1 で止めた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn read(self, word: u64) -> f32 {
        let unused = u64::BITS.saturating_sub(self.bits);
        let top = word.unbounded_shl(unused.saturating_sub(self.shift));
        if self.signed {
            let [low, high, ..] = top.cast_signed().unbounded_shr(unused).to_le_bytes();
            let most = i16::MAX.unbounded_shr(16u32.saturating_sub(self.bits));
            return (f32::from(i16::from_le_bytes([low, high])) * (1.0 / f32::from(most))).max(-1.0);
        }
        let [low, high, ..] = top.unbounded_shr(unused).to_le_bytes();
        let most = u16::MAX.unbounded_shr(16u32.saturating_sub(self.bits));
        f32::from(u16::from_le_bytes([low, high])) / f32::from(most)
    }
}

impl Channel {
    /// 値 `value` を書く桁。
    ///
    /// # 契約
    /// - 後: 符号の無い段は 0 から 1、符号のある段は -1 から 1 で止め、一番大きい値を掛けて最も近い整数 (半分は偶数) へ丸めた値の下の桁 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn raw(self, value: f32) -> u32 {
        if !self.signed {
            // 8 ビットの段は、同じ値を分岐と丸めの呼び出し無しで作る。
            if self.bits == 8 {
                return u32::from(byte(value));
            }
            return quantized(value, self.bits);
        }
        let most = i16::MAX.unbounded_shr(16u32.saturating_sub(self.bits));
        let made = floor_i32((f64::from(value.clamp(-1.0, 1.0)) * f64::from(most)).round_ties_even()).cast_unsigned();
        made & u32::MAX.unbounded_shr(u32::BITS.saturating_sub(self.bits))
    }
}

/// 形式の持つ段の値。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Lanes<T> {
    /// 赤。
    pub(super) red: Option<T>,
    /// 緑。
    pub(super) green: Option<T>,
    /// 青。
    pub(super) blue: Option<T>,
    /// アルファ。
    pub(super) alpha: Option<T>,
    /// 明るさ。
    pub(super) luminance: Option<T>,
}

impl<T> Lanes<T> {
    /// 段 `lane` に値を置く。
    ///
    /// # 契約
    /// - 後: 段の値が `value` @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Lane, T))]
    pub(super) fn put(&mut self, lane: Lane, value: T) {
        let place = match lane {
            Lane::Red => &mut self.red,
            Lane::Green => &mut self.green,
            Lane::Blue => &mut self.blue,
            Lane::Alpha => &mut self.alpha,
            Lane::Luminance => &mut self.luminance,
        };
        *place = Some(value);
    }
}

/// 無い段を埋めた四つの値。`full` は全てを表す値。
///
/// # 契約
/// - 後: 無い色は、明るさがあればその値、色のどれかがあれば `full`、無ければ 0。無いアルファは `full` @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn filled<T: Copy + Default>(lanes: Lanes<T>, full: T) -> Rgba<T> {
    let Lanes { red, green, blue, alpha, luminance } = lanes;
    let none = red.or(green).or(blue).is_none();
    let missing = luminance.absent(Absent::Omitted, if none { T::default() } else { full });
    [red.absent(Absent::Omitted, missing), green.absent(Absent::Omitted, missing), blue.absent(Absent::Omitted, missing), alpha.absent(Absent::Omitted, full)]
}
