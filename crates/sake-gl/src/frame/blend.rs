//! 混ぜ方・ビットの演算・ディザ (glBlendFunc・glLogicOp・GL_DITHER、kikizake の opengl の blend-*・logicop-*・dither-*、
//! Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::frame::pen::Figure;
use crate::frame::cells::largest;
use crate::names::{Compare, DestFactor, LogicOp, SourceFactor};
use crate::number::{octet, unsigned, wide, word};

/// 係数の元になる値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    /// 描く色の同じ成分。
    Source,
    /// 描く色のアルファ。
    SourceAlpha,
    /// 面の色の同じ成分。
    Held,
    /// 面のアルファ。
    HeldAlpha,
}

/// 係数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Factor {
    /// 0。
    Zero,
    /// 1。
    One,
    /// 値そのもの。
    Times(Of),
    /// 1 から値を引いたもの。
    Rest(Of),
    /// 描く色のアルファと、1 から面のアルファを引いたものの、小さい方 (アルファには 1)。
    Saturate,
}

impl From<SourceFactor> for Factor {
    fn from(factor: SourceFactor) -> Factor {
        match factor {
            SourceFactor::Zero => Factor::Zero,
            SourceFactor::One => Factor::One,
            SourceFactor::SrcAlpha => Factor::Times(Of::SourceAlpha),
            SourceFactor::OneMinusSrcAlpha => Factor::Rest(Of::SourceAlpha),
            SourceFactor::DstAlpha => Factor::Times(Of::HeldAlpha),
            SourceFactor::OneMinusDstAlpha => Factor::Rest(Of::HeldAlpha),
            SourceFactor::DstColor => Factor::Times(Of::Held),
            SourceFactor::OneMinusDstColor => Factor::Rest(Of::Held),
            SourceFactor::SrcAlphaSaturate => Factor::Saturate,
        }
    }
}

impl From<DestFactor> for Factor {
    fn from(factor: DestFactor) -> Factor {
        match factor {
            DestFactor::Zero => Factor::Zero,
            DestFactor::One => Factor::One,
            DestFactor::SrcColor => Factor::Times(Of::Source),
            DestFactor::OneMinusSrcColor => Factor::Rest(Of::Source),
            DestFactor::SrcAlpha => Factor::Times(Of::SourceAlpha),
            DestFactor::OneMinusSrcAlpha => Factor::Rest(Of::SourceAlpha),
            DestFactor::DstAlpha => Factor::Times(Of::HeldAlpha),
            DestFactor::OneMinusDstAlpha => Factor::Rest(Of::HeldAlpha),
        }
    }
}

/// 0 から 1 の値から計算した、二つの係数。
///
/// # 契約
/// - 後: 仕様の表の係数。(GL_SRC_ALPHA_SATURATE) はアルファの成分でも二つの小さい方 @test(factors_follow_the_table)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub(crate) fn factors((source, dest): (SourceFactor, DestFactor), [drawn, alpha]: [f64; 2], [held, held_alpha]: [f64; 2]) -> [f64; 2] {
    let of = |which: Of| match which {
        Of::Source => drawn,
        Of::SourceAlpha => alpha,
        Of::Held => held,
        Of::HeldAlpha => held_alpha,
    };
    let one = |factor: Factor| match factor {
        Factor::Zero => 0.0,
        Factor::One => 1.0,
        Factor::Times(which) => of(which),
        Factor::Rest(which) => 1.0 - of(which),
        Factor::Saturate => alpha.min(1.0 - held_alpha),
    };
    [one(Factor::from(source)), one(Factor::from(dest))]
}

/// 混ぜる二つの色。どれも 0 から 255。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    /// 描く色。
    pub source: [f32; 4],
    /// 面の色。
    pub held: [u8; 3],
    /// 面のアルファ (無ければ `None`)。
    pub held_alpha: Option<u8>,
}

/// 一バイトの値の倍率。
const UNIT: f32 = 1.0 / 255.0;

/// 0 から 255 に止めた、切り捨てた値。
///
/// # 契約
/// - 後: 0 から 255 @test(eight_bit_blends_match_windows)
///
/// 篩型で絞らない: どの値でも (端で止める)
pub(super) fn byte(value: f32) -> u8 {
    octet(unsigned(value))
}

/// 8 ビットの成分の面で混ぜた色。
///
/// # 契約
/// - 後: アルファの無い面の線の (SRC_ALPHA, ONE_MINUS_SRC_ALPHA と ONE) と、多角形と画像の (SRC_ALPHA, ONE_MINUS_SRC_ALPHA) は、
///   切り捨てた色とアルファから整数で、他は 8 ビットに丸めない色から単精度で計算して切り捨てた値 @test(eight_bit_blends_match_windows)
///
/// 篩型で絞らない: どの色の組でも
#[must_use]
pub(crate) fn blended((source, dest): (SourceFactor, DestFactor), pair: Pair, figure: Figure) -> [u8; 4] {
    let [red, green, blue, alpha] = pair.source.map(|channel| channel * 255.0);
    let [held_red, held_green, held_blue] = pair.held;
    let held_alpha = pair.held_alpha.absent(Absent::NotFound, u8::MAX);
    // 整数の道が色の積の前に色から引く値 (通らなければ `None`)。
    let less = match (source, dest, pair.held_alpha, figure) {
        (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha, None, Figure::Area | Figure::Image) => Some(1i32),
        (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha | DestFactor::One, None, Figure::Line) => Some(0),
        _ => None,
    };
    if let Some(less) = less {
        let alpha = i32::from(byte(alpha));
        let share = if dest == DestFactor::One { 256 } else { 256i32.saturating_sub(alpha) };
        let over = |source: f32, held: u8| {
            let [source, held] = [byte(source), held].map(i32::from);
            let drawn = source.saturating_sub(less).max(0).saturating_mul(alpha.saturating_sub(1)) >> 8;
            let kept = held.saturating_mul(share) >> 8;
            octet(drawn.saturating_add(kept).clamp(0, 255).cast_unsigned())
        };
        return [over(red, held_red), over(green, held_green), over(blue, held_blue), 0];
    }
    let term = |value: f32, factor: Factor, source: f32, held: f32, is_alpha: bool| {
        let of = |which: Of| match which {
            Of::Source => source,
            Of::SourceAlpha => alpha,
            Of::Held => held,
            Of::HeldAlpha => f32::from(held_alpha),
        };
        match factor {
            Factor::Zero => 0.0,
            Factor::One => value,
            // 色の係数は先に掛けてから割り、アルファの係数は先に割る。
            Factor::Times(which) => match which {
                Of::Source | Of::Held => value * of(which) * UNIT,
                Of::HeldAlpha if pair.held_alpha.is_none() => value,
                Of::SourceAlpha | Of::HeldAlpha => value * (of(which) * UNIT),
            },
            Factor::Rest(which) if which == Of::HeldAlpha && pair.held_alpha.is_none() => 0.0,
            Factor::Rest(which) => value * (1.0 - of(which) * UNIT),
            Factor::Saturate if is_alpha => value,
            Factor::Saturate => value * (alpha * UNIT).min(1.0 - f32::from(held_alpha) * UNIT),
        }
    };
    let (source, dest) = (Factor::from(source), Factor::from(dest));
    let mix = |drawn: f32, held: u8, is_alpha: bool| {
        let held = f32::from(held);
        byte(term(held, dest, drawn, held, is_alpha) + term(drawn, source, drawn, held, is_alpha))
    };
    [mix(red, held_red, false), mix(green, held_green, false), mix(blue, held_blue, false), pair.held_alpha.map(|held| mix(alpha, held, true)).absent(Absent::NotFound, 0)]
}

/// 8 ビットより少ない成分の面で混ぜた色。`bits` は成分のビット数、`add` は切り捨てる前に足す値 (ディザの値か半分)。
///
/// # 契約
/// - 後: 倍精度で混ぜ、成分の最も大きい値を掛けて `add` を足し、切り捨てた値 @test(small_blends_match_windows)
///
/// 篩型で絞らない: どの色の組でも
#[must_use]
pub(crate) fn blended_small((source, dest): (SourceFactor, DestFactor), pair: Pair, bits: [u8; 3], add: f32) -> [u8; 4] {
    let [red, green, blue, alpha] = pair.source.map(|channel| f64::from(rounded(channel)) / 255.0);
    let [red_bits, green_bits, blue_bits] = bits;
    let [held_red, held_green, held_blue] = pair.held;
    let held_alpha = pair.held_alpha.map(|held| f64::from(held) / 255.0).absent(Absent::NotFound, 1.0);
    let (source, dest) = (Factor::from(source), Factor::from(dest));
    let mix = |drawn: f64, held: u8, bits: u8, is_alpha: bool| {
        let most = f64::from(largest(bits));
        let held = f64::from(held) / most;
        let of = |which: Of| match which {
            Of::Source => drawn,
            Of::SourceAlpha => alpha,
            Of::Held => held,
            Of::HeldAlpha => held_alpha,
        };
        let factor = |factor: Factor| match factor {
            Factor::Zero => 0.0,
            Factor::One => 1.0,
            Factor::Times(which) => of(which),
            Factor::Rest(which) => 1.0 - of(which),
            Factor::Saturate if is_alpha => 1.0,
            Factor::Saturate => alpha.min(1.0 - held_alpha),
        };
        let sum = drawn * factor(source) + held * factor(dest);
        octet(word(wide(sum.clamp(0.0, 1.0) * most + f64::from(add))))
    };
    [mix(red, held_red, red_bits, false), mix(green, held_green, green_bits, false), mix(blue, held_blue, blue_bits, false), pair.held_alpha.map(|held| mix(alpha, held, 8, true)).absent(Absent::NotFound, 0)]
}

/// ビットの演算に渡す二つの値。
#[derive(Clone, Copy, Debug)]
pub struct Words {
    /// 描く値。
    pub source: u32,
    /// 面の値。
    pub held: u32,
}

/// ビットの演算 `operation` の結果。
///
/// # 契約
/// - 後: 描く値 `source` と面の値 `held` の、仕様の表のビットごとの演算 @test(logic_operations_follow_the_table)
///
/// 篩型で絞らない: どの値でも (要るビットは呼ぶ側が残す)
#[must_use]
pub const fn logic(operation: LogicOp, Words { source, held }: Words) -> u32 {
    match operation {
        LogicOp::Clear => 0,
        LogicOp::And => source & held,
        LogicOp::AndReverse => source & !held,
        LogicOp::Copy => source,
        LogicOp::AndInverted => !source & held,
        LogicOp::Noop => held,
        LogicOp::Xor => source ^ held,
        LogicOp::Or => source | held,
        LogicOp::Nor => !(source | held),
        LogicOp::Equiv => !(source ^ held),
        LogicOp::Invert => !held,
        LogicOp::OrReverse => source | !held,
        LogicOp::CopyInverted => !source,
        LogicOp::OrInverted => !source | held,
        LogicOp::Nand => !(source & held),
        LogicOp::Set => u32::MAX,
    }
}

/// 比べ方 `compare` で `value` が `held` に対して通るか。
///
/// # 契約
/// - 後: 仕様の表の比べ方 @test(comparisons_follow_the_table)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub(crate) const fn passes(compare: Compare, value: u64, held: u64) -> bool {
    match compare {
        Compare::Never => false,
        Compare::Less => value < held,
        Compare::Equal => value == held,
        Compare::Lequal => value <= held,
        Compare::Greater => value > held,
        Compare::Notequal => value != held,
        Compare::Gequal => value >= held,
        Compare::Always => true,
    }
}

/// 左から `x`、面の上から `down` 番目の画素の、切り捨てる前に足すディザの値。
///
/// # 契約
/// - 後: 4 × 4 の表の値に半分を足して 16 で割った値 (0 より大きく 1 より小さい) @test(dithers_repeat_every_four_pixels)
///
/// 篩型で絞らない: どの点でも (下の 2 ビットだけを使う)
#[must_use]
pub(crate) fn dither(x: u32, down: u32) -> f32 {
    let row: u32 = match down & 3 {
        0 => 0xa280,
        1 => 0x6e4c,
        2 => 0x91b3,
        _ => 0x5d7f,
    };
    let entry = row >> (x & 3).saturating_mul(4) & 15;
    (f32::from(octet(entry)) + 0.5) / 16.0
}

/// 成分 `value` の、8 ビットの固定小数点。
///
/// # 契約
/// - 後: 255 倍を四捨五入した値 @test(eight_bit_blends_match_windows)
///
/// 篩型で絞らない: どの値でも (端で止める)
#[must_use]
pub fn rounded(value: f32) -> u8 {
    byte((value * 255.0 + 0.5).floor())
}

#[cfg(test)]
mod tests {
    use crate::frame::blend::Words;
    use super::{Pair, blended, blended_small, dither, logic, passes, rounded};
    use crate::frame::pen::Figure;
    use crate::names::{Compare, DestFactor, LogicOp, SourceFactor};

    /// 0 から 255 の値の色。
    fn color(channels: [u8; 4]) -> [f32; 4] {
        channels.map(|channel| f32::from(channel) / 255.0)
    }

    #[test]
    fn eight_bit_blends_match_windows() {
        let pair = Pair { source: color([200, 1, 0, 128]), held: [100, 255, 7], held_alpha: None };
        // 整数の道: ((s - 1) * (a - 1) >> 8) + (d * (256 - a) >> 8)。
        assert_eq!(blended((SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha), pair, Figure::Area), [98 + 50, 127, 3, 0]);
        assert_eq!(blended((SourceFactor::One, DestFactor::One), pair, Figure::Area), [255, 255, 7, 0]);
        assert_eq!(blended((SourceFactor::DstAlpha, DestFactor::OneMinusDstAlpha), pair, Figure::Area), [200, 1, 0, 0]);
        // 線の整数の道は色から引かず、点は丸めない色から計算する。
        let seen = Pair { source: [1.0, 0.2, 0.4, 1.0], held: [64, 140, 191], held_alpha: None };
        let over = (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha);
        assert_eq!(blended(over, seen, Figure::Area), [252, 49, 100, 0]);
        assert_eq!(blended(over, seen, Figure::Line), [253, 50, 101, 0]);
        assert_eq!(blended(over, seen, Figure::Point), [255, 51, 102, 0]);
        // アルファ 0 の描く色は、面の色から 1 を引く。
        assert_eq!(blended(over, Pair { source: [0.5, 0.3, 0.7, 0.0], ..seen }, Figure::Area), [63, 139, 190, 0]);
        let added = Pair { source: [0.5, 0.3, 0.7, 0.25], ..seen };
        assert_eq!(blended((SourceFactor::SrcAlpha, DestFactor::One), added, Figure::Line), [94, 158, 234, 0]);
        assert_eq!(blended((SourceFactor::SrcAlpha, DestFactor::One), added, Figure::Area), [95, 159, 235, 0]);
        let with = Pair { held_alpha: Some(64), ..pair };
        assert_eq!(blended((SourceFactor::SrcAlphaSaturate, DestFactor::Zero), with, Figure::Area)[3], 128);
        assert_eq!([0.5, -1.0, 2.0].map(rounded), [128, 0, 255]);
    }

    #[test]
    fn small_blends_match_windows() {
        let pair = Pair { source: color([255, 128, 0, 255]), held: [0, 31, 16], held_alpha: None };
        assert_eq!(blended_small((SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha), pair, [5; 3], 0.5), [31, 16, 0, 0]);
        assert_eq!(blended_small((SourceFactor::Zero, DestFactor::One), pair, [5; 3], 0.5), [0, 31, 16, 0]);
    }

    #[test]
    fn logic_operations_follow_the_table() {
        // 語の下の 4 ビットは、(描く値, 面の値) が (0,0)・(0,1)・(1,0)・(1,1) のときの結果を並べたもの。
        for operation in LogicOp::ALL {
            let bits = [(1, 1), (1, 0), (0, 1), (0, 0)].map(|(source, held)| logic(*operation, Words { source, held }) & 1);
            let word = bits.iter().enumerate().fold(0, |word, (place, bit)| word | bit << place);
            assert_eq!(word, operation.word() & 15, "{operation:?}");
        }
    }

    #[test]
    fn comparisons_follow_the_table() {
        // 語の下の 3 ビットは、小さい・等しい・大きいのどれを通すか。
        for compare in Compare::ALL {
            let word = u32::from(passes(*compare, 1, 2)) | u32::from(passes(*compare, 2, 2)) << 1 | u32::from(passes(*compare, 3, 2)) << 2;
            assert_eq!(word, compare.word() & 7, "{compare:?}");
        }
    }

    #[test]
    fn dithers_repeat_every_four_pixels() {
        assert_eq!([dither(0, 3), dither(1, 3), dither(3, 2), dither(4, 0), dither(2, 1)], [15.5, 7.5, 9.5, 0.5, 14.5].map(|value| value / 16.0));
    }

    #[test]
    fn factors_follow_the_table() {
        let both = |source, dest| super::factors((source, dest), [0.25, 0.5], [0.125, 0.75]);
        assert_eq!(both(SourceFactor::Zero, DestFactor::One), [0.0, 1.0]);
        assert_eq!(both(SourceFactor::DstColor, DestFactor::OneMinusSrcColor), [0.125, 0.75]);
        assert_eq!(both(SourceFactor::SrcAlphaSaturate, DestFactor::OneMinusDstAlpha), [0.25, 0.25]);
    }
}
