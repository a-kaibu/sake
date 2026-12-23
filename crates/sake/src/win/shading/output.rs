//! 画素シェーダーの答えを、深さとステンシルの試しの後で、描く先に混ぜる。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d11draw.golden):
//! - 四つの 8 ビットの描く先は、色を先に 8 ビットへ (最も近い値、半分は偶数へ) 丸め、値を 256 倍、係数を 257 倍した 16 ビットどうしの
//!   積の上の 16 ビットを足して、256 分の 1 へ四捨五入する。係数が 1 の値はそのまま 256 倍。
//!   色とアルファの係数か演算が (アルファの要素で見て) 違うときと、飽和の係数を使うときは、丸めずに 0 と 1 の間に収めた色を単精度で混ぜ、
//!   最後に 8 ビットへ丸める。
//! - 深さは描く範囲の手前と奥の間に収め、単精度のまま比べて書く。

use super::math::unit;
use super::paint::Pixels;

/// 四つの値 (赤・緑・青・アルファ)。
type Four<T> = [T; 4];

/// 比べ方 (D3D11_COMPARISON_FUNC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Compare {
    /// 常に偽。
    Never,
    /// 小さい。
    Less,
    /// 等しい。
    Equal,
    /// 大きくない。
    AtMost,
    /// 大きい。
    Greater,
    /// 等しくない。
    Unequal,
    /// 小さくない。
    AtLeast,
    /// 常に真。
    Always,
}

impl Compare {
    /// 番号 `word` の比べ方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: D3D11_COMPARISON_FUNC の番号の比べ方 @kani(shading_compares)
    ///
    /// 篩型で絞らない: 番号はどの値でも (他は拒む)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Compare::Never,
            2 => Compare::Less,
            3 => Compare::Equal,
            4 => Compare::AtMost,
            5 => Compare::Greater,
            6 => Compare::Unequal,
            7 => Compare::AtLeast,
            8 => Compare::Always,
            _ => return None,
        })
    }

    /// 新しい値 `new` を、在る値 `old` と比べる。
    ///
    /// # 契約
    /// - 後: 比べ方の真偽。NaN は「常に真」と「等しくない」だけが真 @kani(shading_compares)
    #[flux_rs::spec(fn<T>(Self, T, T) -> bool)]
    pub(super) fn holds<T: PartialOrd>(self, new: T, old: T) -> bool {
        match self {
            Compare::Never => false,
            Compare::Less => new < old,
            Compare::Equal => new == old,
            Compare::AtMost => new <= old,
            Compare::Greater => new > old,
            Compare::Unequal => new != old,
            Compare::AtLeast => new >= old,
            Compare::Always => true,
        }
    }
}

/// ステンシルの書き方 (D3D11_STENCIL_OP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Keep {
    /// そのまま。
    Stay,
    /// 0。
    Zero,
    /// 基準の値。
    Replace,
    /// 1 を足し、255 で止める。
    Raise,
    /// 1 を引き、0 で止める。
    Lower,
    /// 全てのビットの逆。
    Invert,
    /// 1 を足し、255 の次は 0。
    Next,
    /// 1 を引き、0 の前は 255。
    Before,
}

impl Keep {
    /// 番号 `word` の書き方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: D3D11_STENCIL_OP の番号の書き方 @kani(shading_stencils)
    ///
    /// 篩型で絞らない: 番号はどの値でも (他は拒む)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Keep::Stay,
            2 => Keep::Zero,
            3 => Keep::Replace,
            4 => Keep::Raise,
            5 => Keep::Lower,
            6 => Keep::Invert,
            7 => Keep::Next,
            8 => Keep::Before,
            _ => return None,
        })
    }

    /// 在る値 `old` と基準 `reference` の、新しい値。
    ///
    /// # 契約
    /// - 後: 書き方の値 @kani(shading_stencils)
    ///
    /// 篩型で絞らない: 値はどの値でも (全ての組で定まる)
    #[flux_rs::spec(fn(Self, u8, u8) -> u8)]
    pub(super) const fn apply(self, old: u8, reference: u8) -> u8 {
        match self {
            Keep::Stay => old,
            Keep::Zero => 0,
            Keep::Replace => reference,
            Keep::Raise => old.saturating_add(1),
            Keep::Lower => old.saturating_sub(1),
            Keep::Invert => !old,
            Keep::Next => old.wrapping_add(1),
            Keep::Before => old.wrapping_sub(1),
        }
    }
}

/// 三角形の一つの向きの、ステンシルの試し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Side {
    /// 試しに落ちたとき。
    pub(in crate::win) fail: Keep,
    /// 深さの試しに落ちたとき。
    pub(in crate::win) behind: Keep,
    /// 両方通ったとき。
    pub(in crate::win) pass: Keep,
    /// 比べ方。
    pub(in crate::win) compare: Compare,
}

/// ステンシルの試し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Stencil {
    /// 読むビットと書くビット。
    pub(in crate::win) masks: [u8; 2],
    /// 基準の値。
    pub(in crate::win) reference: u8,
    /// 表と裏。
    pub(in crate::win) sides: [Side; 2],
}

/// 深さとステンシルの試し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Test {
    /// 深さの比べ方と、書くか。試さなければ `None`。
    pub(in crate::win) depth: Option<(Compare, bool)>,
    /// ステンシル。試さなければ `None`。
    pub(in crate::win) stencil: Option<Stencil>,
}

/// 深さとステンシルの一画素 (D32_FLOAT_S8X24_UINT)。
pub(super) type Deep = [u8; 8];

impl Test {
    /// どの画素も描いてよいか。
    ///
    /// # 契約
    /// - 後: 深さもステンシルも常に通るなら真 @test(blend_words_are_the_measured_ones)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(in crate::win) fn always(&self) -> bool {
        self.depth.is_none_or(|(compare, _)| compare == Compare::Always) && self.stencil.is_none_or(|stencil| stencil.sides.iter().all(|side| side.compare == Compare::Always))
    }

    /// 深さ `depth` の、表なら `front` の画素を、在る画素 `pixel` と試して書く。
    ///
    /// # 契約
    /// - 後: 描いてよければ真。画素は D3D11 の決まりの通りの深さとステンシルになる @test(sake::guests d3d11draw::the_default_host_matches_windows)
    /// - 変える: pixel
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, f32, bool, &mut Deep) -> bool)]
    pub(super) fn draw(&self, depth: f32, front: bool, pixel: &mut Deep) -> bool {
        let [a, b, c, d, stencil, e, f, g] = *pixel;
        let old = f32::from_le_bytes([a, b, c, d]);
        let near = self.depth.is_none_or(|(compare, _)| compare.holds(depth, old));
        let (seen, made) = match &self.stencil {
            None => (true, stencil),
            Some(Stencil { masks: [read, write], reference, sides: [one, other] }) => {
                let side = if front { one } else { other };
                let seen = side.compare.holds(reference & read, stencil & read);
                let act = match (seen, near) {
                    (false, _) => side.fail,
                    (true, false) => side.behind,
                    (true, true) => side.pass,
                };
                (seen, (act.apply(stencil, *reference) & write) | (stencil & !write))
            }
        };
        let drawn = seen && near;
        let kept = if drawn && self.depth.is_some_and(|(_, writes)| writes) { depth } else { old };
        let [a, b, c, d] = kept.to_le_bytes();
        *pixel = [a, b, c, d, made, e, f, g];
        drawn
    }
}

/// 混ぜる係数 (D3D11_BLEND の番号、二つ目の色の元は除く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Weight {
    /// 0。
    Zero,
    /// 1。
    One,
    /// 元の色か、1 からの残り。
    Source(bool),
    /// 元のアルファか、1 からの残り。
    SourceAlpha(bool),
    /// 先のアルファか、1 からの残り。
    TargetAlpha(bool),
    /// 先の色か、1 からの残り。
    Target(bool),
    /// 元のアルファと先の残りの小さい方 (アルファは 1)。
    Saturated,
    /// 渡した係数か、1 からの残り。
    Given(bool),
}

impl Weight {
    /// 番号 `word` の係数。
    ///
    /// # 契約
    /// - 拒む: 無い番号と二つ目の色なら `None`
    /// - 後: D3D11_BLEND の番号の係数 @test(blend_words_are_the_measured_ones)
    ///
    /// 篩型で絞らない: 番号はどの値でも (他は拒む)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Weight::Zero,
            2 => Weight::One,
            3 => Weight::Source(false),
            4 => Weight::Source(true),
            5 => Weight::SourceAlpha(false),
            6 => Weight::SourceAlpha(true),
            7 => Weight::TargetAlpha(false),
            8 => Weight::TargetAlpha(true),
            9 => Weight::Target(false),
            10 => Weight::Target(true),
            11 => Weight::Saturated,
            14 => Weight::Given(false),
            15 => Weight::Given(true),
            _ => return None,
        })
    }

    /// アルファの要素での係数。
    ///
    /// # 契約
    /// - 後: 色の係数はアルファの係数、他はそのまま @test(uneven_mixes_keep_the_fraction)
    #[flux_rs::spec(fn(Self) -> Self)]
    const fn alone(self) -> Self {
        match self {
            Weight::Source(rest) => Weight::SourceAlpha(rest),
            Weight::Target(rest) => Weight::TargetAlpha(rest),
            Weight::Zero | Weight::One | Weight::SourceAlpha(_) | Weight::TargetAlpha(_) | Weight::Saturated | Weight::Given(_) => self,
        }
    }

    /// 要素 `part` の、1 を全てとする係数。
    ///
    /// # 契約
    /// - 後: Direct3D の係数の式の値 @test(uneven_mixes_keep_the_fraction) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は 0)
    #[flux_rs::spec(fn(Self, usize, &Four<f32>, &Four<f32>, &Four<f32>) -> f32)]
    fn share(self, part: usize, source: &Four<f32>, target: &Four<f32>, given: &Four<f32>) -> f32 {
        let pick = |of: &Four<f32>, part: usize| of.get(part).copied().unwrap_or(0.0);
        let (share, rest) = match self {
            Weight::Zero => (0.0, false),
            Weight::One => (1.0, false),
            Weight::Source(rest) => (pick(source, part), rest),
            Weight::SourceAlpha(rest) => (pick(source, 3), rest),
            Weight::TargetAlpha(rest) => (pick(target, 3), rest),
            Weight::Target(rest) => (pick(target, part), rest),
            Weight::Saturated if part == 3 => (1.0, false),
            Weight::Saturated => (pick(source, 3).min(1.0 - pick(target, 3)), false),
            Weight::Given(rest) => (pick(given, part), rest),
        };
        if rest { 1.0 - share } else { share }
    }

    /// 要素 `part` の値 `value` に、係数を掛けたもの (値の 1 が 256)。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の積の上の 16 ビット @test(blend_words_are_the_measured_ones) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は 0)
    #[flux_rs::spec(fn(Self, u8, usize, Four<u8>, Four<u8>, Four<u8>) -> u16)]
    fn times(self, value: u8, part: usize, source: Four<u8>, target: Four<u8>, given: Four<u8>) -> u16 {
        let pick = |of: Four<u8>, part: usize| of.get(part).copied().unwrap_or(0);
        let (share, rest) = match self {
            Weight::Zero => return 0,
            Weight::One => return u16::from_le_bytes([0, value]),
            Weight::Source(rest) => (pick(source, part), rest),
            Weight::SourceAlpha(rest) => (pick(source, 3), rest),
            Weight::TargetAlpha(rest) => (pick(target, 3), rest),
            Weight::Target(rest) => (pick(target, part), rest),
            Weight::Saturated if part == 3 => return u16::from_le_bytes([0, value]),
            Weight::Saturated => (pick(source, 3).min(!pick(target, 3)), false),
            Weight::Given(rest) => (pick(given, part), rest),
        };
        let share = if rest { !share } else { share };
        // 256 倍と 257 倍の積の上の 16 ビット。
        let product = u16::from(value).wrapping_mul(u16::from(share));
        product.wrapping_add(product >> 8)
    }
}

/// 混ぜる演算 (D3D11_BLEND_OP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Join {
    /// 和。
    Add,
    /// 元から先を引く。
    Subtract,
    /// 先から元を引く。
    Reverse,
    /// 係数の無い、小さい方。
    Min,
    /// 係数の無い、大きい方。
    Max,
}

impl Join {
    /// 番号 `word` の演算。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None`
    /// - 後: D3D11_BLEND_OP の番号の演算 @test(blend_words_are_the_measured_ones)
    ///
    /// 篩型で絞らない: 番号はどの値でも (他は拒む)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Join::Add,
            2 => Join::Subtract,
            3 => Join::Reverse,
            4 => Join::Min,
            5 => Join::Max,
            _ => return None,
        })
    }
}

/// 色かアルファの混ぜ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Mix {
    /// 元の係数。
    pub(in crate::win) source: Weight,
    /// 先の係数。
    pub(in crate::win) target: Weight,
    /// 演算。
    pub(in crate::win) join: Join,
}

impl Mix {
    /// 色のこの混ぜ方とアルファの `alpha` が一つの式で、飽和の係数が無いか。
    ///
    /// # 契約
    /// - 後: アルファの要素での係数と演算が同じで、飽和の係数を使わなければ `true` @test(uneven_mixes_keep_the_fraction)
    #[flux_rs::spec(fn(Self, Mix) -> bool)]
    fn even(self, alpha: Mix) -> bool {
        let sides = [self.source, self.target];
        self.join == alpha.join && sides.map(Weight::alone) == [alpha.source, alpha.target].map(Weight::alone) && !sides.contains(&Weight::Saturated)
    }
}

/// 描く先への書き方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Merge {
    /// 色とアルファの混ぜ方。混ぜなければ `None`。
    pub(in crate::win) mixes: Option<[Mix; 2]>,
    /// 渡した係数。
    pub(in crate::win) factor: Four<f32>,
    /// 書く要素。
    pub(in crate::win) mask: Four<bool>,
}

/// 0 から 1 の値の、最も近い 8 ビットの値。
///
/// # 契約
/// - 後: NaN は 0、範囲の外は端、他は 255 倍に最も近い整数 (半分は偶数) @test(blend_words_are_the_measured_ones)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> u8)]
pub(super) fn byte(value: f32) -> u8 {
    // 2^23 を足すと小数部が最も近い整数 (半分は偶数) へ丸まり、仮数の下の 8 ビットが答えになる。
    let [low, ..] = (unit(value) * 255.0 + 8_388_608.0).to_bits().to_le_bytes();
    low
}

impl Merge {
    /// 前の画素を読まずに、全ての要素を書くか。
    ///
    /// # 契約
    /// - 後: 混ぜず、書かない要素も無ければ真 @test(blend_words_are_the_measured_ones)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(in crate::win) const fn replaces(&self) -> bool {
        self.mixes.is_none() && matches!(self.mask, [true, true, true, true])
    }

    /// 元の色の語 `source` を、並び `pixels` の画素 `line` に混ぜる。
    ///
    /// # 契約
    /// - 後: 8 ビットの並びは [`Merge::bytes`]、単精度の並びは書く要素の語がそのまま @test(blend_words_are_the_measured_ones) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    /// - 変える: line
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, Pixels, Four<u32>, &mut [u8]))]
    pub(super) fn pixel(&self, pixels: Pixels, source: Four<u32>, line: &mut [u8]) {
        let bytes = match (pixels, line.first_chunk::<4>()) {
            (Pixels::Rgba, Some(under)) => self.bytes(source.map(f32::from_bits), *under),
            (Pixels::Bgra, Some(under)) => {
                let [blue, green, red, alpha] = *under;
                let [red, green, blue, alpha] = self.bytes(source.map(f32::from_bits), [red, green, blue, alpha]);
                [blue, green, red, alpha]
            }
            (Pixels::Singles | Pixels::Single, _) => {
                for ((old, new), wanted) in line.chunks_mut(4).zip(source).zip(self.mask) {
                    if wanted {
                        old.iter_mut().zip(new.to_le_bytes()).for_each(|(old, new)| *old = new);
                    }
                }
                return;
            }
            (Pixels::Rgba | Pixels::Bgra, None) => return,
        };
        line.iter_mut().zip(bytes).for_each(|(old, new)| *old = new);
    }

    /// 単精度で混ぜた色。
    ///
    /// # 契約
    /// - 後: 0 と 1 の間に収めて 8 ビットへ丸めた値 @test(uneven_mixes_keep_the_fraction) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn([&Mix; _], &Four<f32>, &Four<f32>, &Four<f32>) -> Four<u8>)]
    fn fine([color, alpha]: [&Mix; 2], source: &Four<f32>, target: &Four<f32>, given: &Four<f32>) -> Four<u8> {
        let mut made = [0; 4];
        for (part, ((made, new), old)) in made.iter_mut().zip(source).zip(target).enumerate() {
            let mix = if part == 3 { alpha } else { color };
            let (fresh, kept) = (new * mix.source.share(part, source, target, given), old * mix.target.share(part, source, target, given));
            *made = byte(match mix.join {
                Join::Add => fresh + kept,
                Join::Subtract => fresh - kept,
                Join::Reverse => kept - fresh,
                Join::Min => new.min(*old),
                Join::Max => new.max(*old),
            });
        }
        made
    }

    /// 元の色 `source` を、赤・緑・青・アルファの順の画素 `under` に混ぜた画素。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の値。書かない要素は変わらない @test(blend_words_are_the_measured_ones) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, Four<f32>, Four<u8>) -> Four<u8>)]
    pub(super) fn bytes(&self, source: Four<f32>, under: Four<u8>) -> Four<u8> {
        let (exact, source) = (source, source.map(byte));
        let mut made = source;
        if let Some([color, alpha]) = &self.mixes && !color.even(*alpha) {
            made = Merge::fine([color, alpha], &exact.map(unit), &under.map(|part| f32::from(part) / 255.0), &self.factor);
        } else if let Some([color, alpha]) = &self.mixes {
            let given = self.factor.map(byte);
            for (part, (made, old)) in made.iter_mut().zip(under).enumerate() {
                let mix = if part == 3 { alpha } else { color };
                let new = mix.source.times(*made, part, source, under, given);
                let kept = mix.target.times(old, part, source, under, given);
                *made = match mix.join {
                    Join::Add => nearest(new.saturating_add(kept)),
                    Join::Subtract => nearest(new.saturating_sub(kept)),
                    Join::Reverse => nearest(kept.saturating_sub(new)),
                    Join::Min => old.min(*made),
                    Join::Max => old.max(*made),
                };
            }
        }
        for ((made, old), wanted) in made.iter_mut().zip(under).zip(self.mask) {
            if !wanted {
                *made = old;
            }
        }
        made
    }
}

/// 1 が 256 の値を四捨五入した 8 ビットの値。
///
/// # 契約
/// - 後: 256 分の 1 に最も近い整数。255 で止まる @test(blend_words_are_the_measured_ones)
///
/// 篩型で絞らない: 値はどの値でも (止めるだけ)
#[flux_rs::spec(fn(u16) -> u8)]
const fn nearest(value: u16) -> u8 {
    let [_, made] = value.saturating_add(128).to_le_bytes();
    made
}


#[cfg(test)]
mod tests {
    use super::{Join, Merge, Mix, Weight, byte};

    /// よく使う混ぜ方の、透けない色と透明な色。
    #[test]
    fn uneven_mixes_keep_the_fraction() {
        let mix = |source: u32, target: u32| Mix { source: Weight::of(source).unwrap(), target: Weight::of(target).unwrap(), join: Join::Add };
        assert!(mix(9, 10).even(mix(7, 8)) && mix(3, 4).even(mix(5, 6)));
        assert!(!mix(5, 1).even(mix(1, 2)) && !mix(11, 2).even(mix(11, 2)));
        let paint = |color: Mix, alpha: Mix, source: [f32; 4]| {
            Merge { mixes: Some([color, alpha]), factor: [0.5; 4], mask: [true; 4] }.bytes(source, [10, 20, 30, 40])
        };
        // 0.3 の色は 8 ビットに丸めると 76 だが、丸めずに 0.5 を掛けると 38.25、0.302 なら 38.505 になる。
        assert_eq!(paint(mix(5, 1), mix(1, 2), [0.3, 0.302, 2.0, 0.5]), [38, 39, 128, 40]);
        assert_eq!(paint(mix(11, 2), mix(11, 2), [1.0, 0.0, 0.5, 0.9]), [225, 20, 138, 255]);
        assert_eq!(paint(mix(7, 8), mix(14, 15), [1.0, 0.0, 0.0, 1.0]), [48, 17, 25, 148]);
    }

    #[test]
    fn blend_words_are_the_measured_ones() {
        let mix = |source: u32, target: u32| Mix { source: Weight::of(source).unwrap(), target: Weight::of(target).unwrap(), join: Join::of(1).unwrap() };
        let merge = |mix: Mix| Merge { mixes: Some([mix; 2]), factor: [0.5; 4], mask: [true; 4] };
        let paint = |merge: Merge, source: [f32; 4]| merge.bytes(source, [10, 20, 30, 40]);
        let over = merge(mix(5, 6));
        assert_eq!(paint(over, [1.0, 0.0, 1.0, 1.0]), [255, 0, 255, 255]);
        assert_eq!(paint(over, [1.0, 0.0, 1.0, 0.0]), [10, 20, 30, 40]);
        assert_eq!(paint(merge(mix(2, 2)), [1.0, 0.0, 0.0, 1.0]), [255, 20, 30, 255]);
        let plain = Merge { mixes: None, factor: [0.0; 4], mask: [true, false, true, false] };
        assert_eq!(paint(plain, [f32::NAN, 1.0, 0.5, 1.0]), [0, 20, 128, 40]);
        assert!(!plain.replaces() && Merge { mask: [true; 4], ..plain }.replaces() && !over.replaces());
        assert_eq!([Weight::of(0), Weight::of(12), Weight::of(16), Weight::of(20)], [None; 4]);
        assert_eq!([0.0, 0.5 / 255.0, 1.5 / 255.0, 2.0].map(byte), [0, 0, 2, 255]);
    }
}
