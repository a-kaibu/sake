//! 描く先との混ぜ。
//!
//! 節: D3D9.BLEND (8 ビットの形式は、8 ビットの値と割合の積を x × f × 257 >> 8 の 256 分の一で作り、足してから半分を切り上げる。割合が ONE なら
//! 値そのもの)、D3D9.BLEND.TIE (SRCALPHASAT と、アルファの無い描く先は、正確な和の最も近い値)、D3D9.BLEND.FORMAT (他の形式は単精度)、
//! D3D9.BLEND.FACTOR (Direct3D 8 の D3DBLEND_BLENDFACTOR は白)。

use super::color::{Rgba, byte, share};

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
pub(in crate::win) struct Factor {
    /// 元。
    term: Term,
    /// 1 から引くか。
    inverted: bool,
}

/// 混ぜ方 (D3DBLENDOP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Mix {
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
pub(in crate::win) struct Blend {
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
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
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
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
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

/// 一つの段の、割合の元になる値。
#[derive(Clone, Copy, Debug)]
struct Lane<T> {
    /// 元の値。
    source: T,
    /// 先の値。
    target: T,
    /// 元のアルファ。
    source_alpha: T,
    /// 1 から先のアルファを引いた値。
    clear: T,
    /// 先のアルファ。
    target_alpha: T,
    /// アルファの段か。
    is_alpha: bool,
}

impl Term {
    /// 段 `lane` の値。
    ///
    /// # 契約
    /// - 後: 元の値。`zero` と `full` は 0 と全てを表す値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &Lane<T>, T, T) -> T)]
    fn value<T: Copy + PartialOrd>(self, lane: &Lane<T>, zero: T, full: T) -> T {
        match self {
            Term::Zero => zero,
            Term::White => full,
            Term::Source => lane.source,
            Term::SourceAlpha => lane.source_alpha,
            Term::TargetAlpha => lane.target_alpha,
            Term::Target => lane.target,
            Term::Saturated if lane.is_alpha => full,
            Term::Saturated if lane.source_alpha < lane.clear => lane.source_alpha,
            Term::Saturated => lane.clear,
        }
    }
}

/// 元 `source` と先 `target` の段ごとの値。`invert` は 1 から引く。
///
/// # 契約
/// - 後: 赤・緑・青・アルファの順の段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn([T; _], [T; _], fn(T) -> T) -> [Lane<T>; _])]
fn lanes<T: Copy>(source: Rgba<T>, target: Rgba<T>, invert: fn(T) -> T) -> [Lane<T>; 4] {
    let ([sr, sg, sb, source_alpha], [tr, tg, tb, target_alpha]) = (source, target);
    let lane = |source, target, is_alpha| Lane { source, target, source_alpha, clear: invert(target_alpha), target_alpha, is_alpha };
    [lane(sr, tr, false), lane(sg, tg, false), lane(sb, tb, false), lane(source_alpha, target_alpha, true)]
}

/// 値 `value` と割合 `share` の積の、256 分の一の値。`exact` なら割合は ONE。
///
/// # 契約
/// - 後: ONE なら値の 256 倍、他は値 × 割合 × 257 を 256 で割って切り捨てた値 @kani(fixed3d_products)
///
/// 篩型で絞らない: 値はどれも 8 ビット
#[flux_rs::spec(fn(u8, u8, bool) -> i32)]
pub(super) fn product(value: u8, share: u8, exact: bool) -> i32 {
    let value = i32::from(value);
    if exact { value.wrapping_mul(256) } else { value.wrapping_mul(i32::from(share)).wrapping_mul(257) >> 8 }
}

impl Blend {
    /// Direct3D 8 の D3DRS_SRCBLEND `source`、D3DRS_DESTBLEND `target`、D3DRS_BLENDOP `mix` の混ぜ。
    ///
    /// # 契約
    /// - 拒む: 無い割合か混ぜ方なら `None`
    /// - 後: BOTHSRCALPHA と BOTHINVSRCALPHA は、元にあれば元、無ければ先のもので両方の割合が決まる @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32, u32, u32) -> Option<Self>)]
    pub(in crate::win) fn eight(source: u32, target: u32, mix: u32) -> Option<Self> {
        let (source, target) = match (source, target) {
            (12, _) | (0..=11 | 14.., 12) => (5, 6),
            (13, _) | (0..=11 | 14.., 13) => (6, 5),
            pair => pair,
        };
        Some(Blend { source: Factor::of(source)?, target: Factor::of(target)?, mix: Mix::of(mix)? })
    }

    /// 8 ビットの描く先の、元 `source` と先 `target` を混ぜた色。`padded` ならアルファの無い描く先。
    ///
    /// # 契約
    /// - 後: 段ごとの、8 ビットへ丸めた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれも 8 ビット
    #[flux_rs::spec(fn(Self, [u8; _], [u8; _], bool) -> [u8; _])]
    pub(super) fn whole(self, source: Rgba<u8>, target: Rgba<u8>, padded: bool) -> Rgba<u8> {
        let nearest = padded || [self.source, self.target].iter().any(|factor| factor.term == Term::Saturated);
        lanes(source, target, |value| !value).map(|lane| {
            let of = |factor: Factor| {
                let value = factor.term.value(&lane, 0, u8::MAX);
                if factor.inverted { !value } else { value }
            };
            let (from, to) = (of(self.source), of(self.target));
            let (one, two) = if nearest {
                (i32::from(lane.source).wrapping_mul(i32::from(from)), i32::from(lane.target).wrapping_mul(i32::from(to)))
            } else {
                (product(lane.source, from, self.source == ONE), product(lane.target, to, self.target == ONE))
            };
            let sum = match self.mix {
                Mix::Add => one.wrapping_add(two),
                Mix::Subtract => one.wrapping_sub(two),
                Mix::Reverse => two.wrapping_sub(one),
                Mix::Least => return lane.source.min(lane.target),
                Mix::Most => return lane.source.max(lane.target),
            }
            .max(0);
            let made = if nearest { sum.wrapping_mul(2).wrapping_add(255) / 510 } else { sum.wrapping_add(128) >> 8 };
            let [made, ..] = made.min(255).to_le_bytes();
            made
        })
    }

    /// 他の形式の描く先の、元 `source` と先 `target` を混ぜた色。
    ///
    /// # 契約
    /// - 後: 元を 0 から 1 で止めて単精度で混ぜた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _], [f32; _]) -> [f32; _])]
    pub(super) fn real(self, source: Rgba, target: Rgba) -> Rgba {
        lanes(source.map(|value| value.clamp(0.0, 1.0)), target, |value| 1.0 - value).map(|lane| {
            let of = |factor: Factor| {
                let value = factor.term.value(&lane, 0.0, 1.0);
                if factor.inverted { 1.0 - value } else { value }
            };
            let (one, two) = (lane.source * of(self.source), lane.target * of(self.target));
            match self.mix {
                Mix::Add => one + two,
                Mix::Subtract => one - two,
                Mix::Reverse => two - one,
                Mix::Least => lane.source.min(lane.target),
                Mix::Most => lane.source.max(lane.target),
            }
        })
    }

    /// 色 `source` を、先の画素の色 `target` に混ぜた色。`whole` は描く先の段がどれも 8 ビットか、`padded` は X の桁があるか。
    ///
    /// # 契約
    /// - 後: 8 ビットの描く先なら [`Self::whole`]、他は [`Self::real`] @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _], [f32; _], (bool, bool)) -> [f32; _])]
    pub(super) fn mixed(self, source: Rgba, target: Rgba, (whole, padded): (bool, bool)) -> Rgba {
        if crate::k(150) && (padded || [self.source, self.target].iter().any(|f| f.term == Term::Saturated)) { return self.real(source, target); }
        if whole { self.whole(source.map(byte), target.map(byte), padded).map(share) } else { self.real(source, target) }
    }
}
