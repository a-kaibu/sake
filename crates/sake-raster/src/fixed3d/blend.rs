//! 描く先との混ぜ。
//!
//! 節: D3D9.BLEND (8 ビットの形式は、8 ビットの値と割合の積を x × f × 257 >> 8 の 256 分の一で作り、足してから半分を切り上げる。割合が ONE なら
//! 値そのもの)、D3D9.BLEND.TIE (SRCALPHASAT と、アルファの無い描く先は、正確な和の最も近い値)、D3D9.BLEND.FORMAT (他の形式は単精度)、
//! D3D9.BLEND.FACTOR (Direct3D 8 の D3DBLEND_BLENDFACTOR は白)。

use super::color::{Rgba, each_byte, share};

#[cfg(test)]
mod tests;

/// 割合の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Term {
    /// 0。
    Zero,
    /// 白。
    White,
    /// 元の色の同じ段。
    Source,
    /// 元のアルファ。
    SourceAlpha,
    /// 先のアルファ。
    TargetAlpha,
    /// 先の色の同じ段。
    Target,
    /// 元のアルファと、1 から先のアルファを引いた値の小さい方。アルファの段では 1。
    Saturated,
}

/// 混ぜる割合 (D3DBLEND)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Factor {
    /// 元。
    term: Term,
    /// 1 から引くか。
    inverted: bool,
}

/// 混ぜ方 (D3DBLENDOP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    /// 和。
    Add,
    /// 元から先を引く。
    Subtract,
    /// 先から元を引く。
    Reverse,
    /// 小さい方 (割合は使わない)。
    Least,
    /// 大きい方 (割合は使わない)。
    Most,
}

/// 描く先との混ぜ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blend {
    /// 元の割合。
    source: Factor,
    /// 先の割合。
    target: Factor,
    /// 混ぜ方。
    mix: Mix,
}

/// ONE の割合。
const ONE: Factor = Factor { term: Term::Zero, inverted: true };

impl Factor {
    /// 番号 `code` (D3DBLEND) の割合。
    ///
    /// # 契約
    /// - 拒む: 元と先の両方を決める番号 (BOTHSRCALPHA・BOTHINVSRCALPHA) と、無い番号なら `None`
    /// - 後: 番号の割合 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    const fn of(code: u32) -> Option<Self> {
        let (term, inverted) = match code {
            1 => (Term::Zero, false),
            2 => (Term::Zero, true),
            3 => (Term::Source, false),
            4 => (Term::Source, true),
            5 => (Term::SourceAlpha, false),
            6 => (Term::SourceAlpha, true),
            7 => (Term::TargetAlpha, false),
            8 => (Term::TargetAlpha, true),
            9 => (Term::Target, false),
            10 => (Term::Target, true),
            11 => (Term::Saturated, false),
            14 => (Term::White, false),
            15 => (Term::White, true),
            _ => return None,
        };
        Some(Factor { term, inverted })
    }
}

impl Mix {
    /// 番号 `code` (D3DBLENDOP) の混ぜ方。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None` (x86 の実行系は描くと落ちる: D3D9.BLEND.OPX86)
    /// - 後: 番号の混ぜ方 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Mix::Add,
            2 => Mix::Subtract,
            3 => Mix::Reverse,
            4 => Mix::Least,
            5 => Mix::Most,
            _ => return None,
        })
    }
}

/// 一つの画素の、赤・緑・青・アルファの順の元と先の値。
#[derive(Clone, Copy, Debug)]
struct Pair<T> {
    /// 元の値。
    source: [T; 4],
    /// 先の値。
    target: [T; 4],
}

impl Factor {
    /// 四つの段の割合。`zero` と `full` は 0 と全てを表す値、`invert` は 1 から引く。
    ///
    /// # 契約
    /// - 後: 段ごとの割合。SRCALPHASAT のアルファの段は全て @test(the_factors_and_the_mix_of_four_lanes_are_those_of_each_lane_alone)
    fn shares<T: Copy + PartialOrd>(self, Pair { source, target }: &Pair<T>, [zero, full]: [T; 2], invert: fn(T) -> T) -> [T; 4] {
        // 元の割合は画素に一度だけ見る。段ごとに見ると、段の数だけ分岐する。
        let ([.., source_alpha], [.., target_alpha]) = (*source, *target);
        let made = match self.term {
            Term::Zero => [zero; 4],
            Term::White => [full; 4],
            Term::Source => *source,
            Term::SourceAlpha => [source_alpha; 4],
            Term::TargetAlpha => [target_alpha; 4],
            Term::Target => *target,
            Term::Saturated => {
                let clear = invert(target_alpha);
                let least = if source_alpha < clear { source_alpha } else { clear };
                [least, least, least, full]
            }
        };
        if !self.inverted {
            return made;
        }
        let [red, green, blue, alpha] = made;
        [invert(red), invert(green), invert(blue), invert(alpha)]
    }
}

/// 値 `value` と割合 `share` の積の、256 分の一の値。`exact` なら割合は ONE。
///
/// # 契約
/// - 後: ONE なら値の 256 倍、他は値 × 割合 × 257 を 256 で割って切り捨てた値 @kani(fixed3d_products)
pub(super) fn product(value: u8, share: u8, exact: bool) -> i32 {
    let value = i32::from(value);
    if exact { value.wrapping_mul(256) } else { value.wrapping_mul(i32::from(share)).wrapping_mul(257) >> 8 }
}

/// Direct3D 8 の混ぜの状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlendCodes {
    /// D3DRS_SRCBLEND。
    pub source: u32,
    /// D3DRS_DESTBLEND。
    pub target: u32,
    /// D3DRS_BLENDOP。
    pub mix: u32,
}

impl Blend {
    /// Direct3D 8 の状態の番号の混ぜ。
    ///
    /// # 契約
    /// - 拒む: 無い割合か混ぜ方なら `None`
    /// - 後: BOTHSRCALPHA と BOTHINVSRCALPHA は、元にあれば元、無ければ先のもので両方の割合が決まる @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub fn eight(BlendCodes { source, target, mix }: BlendCodes) -> Option<Self> {
        let (source, target) = match (source, target) {
            (12, _) | (0..=11 | 14.., 12) => (5, 6),
            (13, _) | (0..=11 | 14.., 13) => (6, 5),
            pair => pair,
        };
        Some(Blend { source: Factor::of(source)?, target: Factor::of(target)?, mix: Mix::of(mix)? })
    }

    /// 8 ビットの描く先の、元 `source` と先 `target` を混ぜた色。
    ///
    /// # 契約
    /// - 後: 段ごとの、8 ビットへ丸めた値 @test(the_factors_and_the_mix_of_four_lanes_are_those_of_each_lane_alone)
    pub(super) fn whole(self, source: Rgba<u8>, target: Rgba<u8>) -> Rgba<u8> {
        let pair = Pair { source, target };
        let ends = [0, u8::MAX];
        let (from, to) = (self.source.shares(&pair, ends, |value| !value), self.target.shares(&pair, ends, |value| !value));
        let (first, second) = (self.source == ONE, self.target == ONE);
        let made = |sum: i32| {
            let [made, ..] = (sum.max(0).wrapping_add(128) >> 8).min(255).to_le_bytes();
            made
        };
        let ([sr, sg, sb, sa], [tr, tg, tb, ta]) = (source, target);
        let ([fr, fg, fb, fa], [gr, gg, gb, ga]) = (from, to);
        let products = |source, share, target, other| (product(source, share, first), product(target, other, second));
        let [red, green, blue, alpha] = [products(sr, fr, tr, gr), products(sg, fg, tg, gg), products(sb, fb, tb, gb), products(sa, fa, ta, ga)];
        // 配列の `map` は wasm で呼び出しが残るので、四つの段を一つずつ混ぜる。
        let summed = |join: fn((i32, i32)) -> i32| [made(join(red)), made(join(green)), made(join(blue)), made(join(alpha))];
        match self.mix {
            Mix::Add => summed(|(one, two)| one.wrapping_add(two)),
            Mix::Subtract => summed(|(one, two)| one.wrapping_sub(two)),
            Mix::Reverse => summed(|(one, two)| two.wrapping_sub(one)),
            Mix::Least => [sr.min(tr), sg.min(tg), sb.min(tb), sa.min(ta)],
            Mix::Most => [sr.max(tr), sg.max(tg), sb.max(tb), sa.max(ta)],
        }
    }

    /// 他の形式の描く先の、元 `source` と先 `target` を混ぜた色。
    ///
    /// # 契約
    /// - 後: 元を 0 から 1 で止めて単精度で混ぜた値 @test(the_factors_and_the_mix_of_four_lanes_are_those_of_each_lane_alone)
    pub(super) fn real(self, source: Rgba, target: Rgba) -> Rgba {
        let [red, green, blue, alpha] = source;
        let held = [red.clamp(0.0, 1.0), green.clamp(0.0, 1.0), blue.clamp(0.0, 1.0), alpha.clamp(0.0, 1.0)];
        let pair = Pair { source: held, target };
        let ([sr, sg, sb, sa], [tr, tg, tb, ta]) = (held, target);
        let ends = [0.0, 1.0];
        let ([fr, fg, fb, fa], [gr, gg, gb, ga]) = (self.source.shares(&pair, ends, |value| 1.0 - value), self.target.shares(&pair, ends, |value| 1.0 - value));
        match self.mix {
            Mix::Add => [sr * fr + tr * gr, sg * fg + tg * gg, sb * fb + tb * gb, sa * fa + ta * ga],
            Mix::Subtract => [sr * fr - tr * gr, sg * fg - tg * gg, sb * fb - tb * gb, sa * fa - ta * ga],
            Mix::Reverse => [tr * gr - sr * fr, tg * gg - sg * fg, tb * gb - sb * fb, ta * ga - sa * fa],
            Mix::Least => [sr.min(tr), sg.min(tg), sb.min(tb), sa.min(ta)],
            Mix::Most => [sr.max(tr), sg.max(tg), sb.max(tb), sa.max(ta)],
        }
    }

    /// 色 `source` を、先の画素の色 `target` に混ぜた色。`whole` は描く先の段がどれも 8 ビットか、`padded` は X の桁があるか。
    ///
    /// # 契約
    /// - 後: X の桁の無い 8 ビットの描く先で、割合に SRCALPHASAT が無ければ [`Self::whole`]、他は [`Self::real`] @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn mixed(self, source: Rgba, target: Rgba, (whole, padded): (bool, bool)) -> Rgba {
        let is_real = padded || [self.source, self.target].iter().any(|factor| factor.term == Term::Saturated);
        if whole && !is_real {
            let [red, green, blue, alpha] = self.whole(each_byte(source), each_byte(target));
            [share(red), share(green), share(blue), share(alpha)]
        } else {
            self.real(source, target)
        }
    }
}
