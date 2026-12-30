//! ClearType の描画の命令の実行が、白黒の実行と違う所。
//!
//! 横へ射影する丸めは 1/16 画素の升目で行い、命令の点の横の関わり (どの点がどの点から置かれたか) を覚えて、IUP[x] の前 (無ければ
//! 命令の終わり) に、白黒の描画の送り幅と比例の送り幅の比に合わせて点を横へ寄せる。
//! 規則の出どころは project の測定の覚え (ClearType の命令の実行) で、CI の Windows の Microsoft Sans Serif の画素
//! (guest/shellglyphs.golden) と合う。

use sake_num::{Absent, OrAbsent as _};

mod raster;

pub use raster::{Compatible, Raster};

use super::{Knot, Machine, PHANTOMS, PIXEL, Zone, scaled};
mod links;
mod settle;

/// 横の丸めの升目: 1 画素の分け数。
const GRID: i64 = 16;
/// 1/16 画素の 1/64 画素の数。
const SIXTEENTH: i64 = PIXEL / GRID;
/// 寄せる点を親へたどる深さの上限。超える字は断る。
const CHAIN: usize = 1000;
/// 読むと 0 になる記憶域の番号: 字の間隔を整える関数を持つ面が、白黒の描画でだけ働かせる印を置く所。
const SPACING: usize = 24;
/// 字の間隔を整える関数の番号。
const SPACING_FUNCTIONS: [i64; 6] = [0, 1, 2, 4, 7, 8];
/// 字の間隔を整える関数の本体の始まり: SVTCA[x]、(RTG)、PUSHB[1] 24、RS、IF。
const SPACING_BODIES: [&[u8]; 2] = [&[0x01, 0xB0, 0x18, 0x43, 0x58], &[0x01, 0x18, 0xB0, 0x18, 0x43, 0x58]];
/// 大きさごとに点をずらす関数の本体の始まり。この中の SHPIX は、縦に触った点を縦へ動かすときだけ働く。
const DELTA_BODIES: [&[u8]; 2] = [&[0x4B, 0x53, 0x23, 0x4B, 0x51, 0x5A, 0x58, 0x38], &[0x4B, 0x54, 0x58, 0x38]];

/// 点の置かれた元。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Parents {
    /// どの点からも置かれていない。
    #[default]
    None,
    /// 一つの点と同じだけ寄せる。
    One(usize),
    /// 二つの点の間の元の位置の比で寄せる。
    Two(usize, usize),
}

/// 一つの点の横の関わり。
#[derive(Clone, Copy, Debug, Default)]
struct Link {
    parents: Parents,
    /// 同じ幅で寄せる、太さの相手の点。
    partner: Option<usize>,
    /// 関わりが輪になる所があったか。
    cyclic: bool,
    /// 今寄せる量を求めている途中か。
    visiting: bool,
    /// 寄せ終えた量。
    shifted: Option<i64>,
}

/// 一つの字の命令の実行の間の、ClearType だけの状態。
#[derive(Clone, Debug, Default)]
pub(super) struct Glyph {
    /// 点ごとの関わり。複合のグリフの全体の命令では寄せないので空。
    links: Vec<Link>,
    /// 点を寄せ終えたか。
    adjusted: bool,
    /// IUP[x] と IUP[y] を実行したか。
    pub(super) filled_across: bool,
    pub(super) filled_up: bool,
    /// 実行中の、大きさごとに点をずらす関数の深さ。
    pub(super) deltas: u32,
    /// 最後に向きを決めた二点 (SPVTL・SFVTL・SDPVTL)。
    pub(super) line: Option<(usize, usize)>,
}

impl Glyph {
    /// 点が `points` 個の字の始まりの状態。`linked` でなければ点を寄せない。
    pub(super) fn starting(points: usize, linked: bool) -> Glyph {
        Glyph { links: vec![Link::default(); if linked { points } else { 0 }], ..Glyph::default() }
    }
}

/// 関数の本体が、大きさごとに点をずらす関数の形か。
///
/// # 契約
/// - 後: 本体が [`DELTA_BODIES`] のどれかで始まれば真 @test(the_delta_functions_are_recognized_by_their_start)
pub(super) fn shifts_by_size(body: &[u8]) -> bool {
    DELTA_BODIES.iter().any(|start| body.starts_with(start))
}

/// 字の間隔を整える関数を持つか。
pub(super) fn spaces_letters<'a>(body: impl Fn(i64) -> Option<&'a [u8]>) -> bool {
    SPACING_FUNCTIONS.iter().any(|&function| body(function).is_some_and(|found| SPACING_BODIES.iter().any(|start| found.starts_with(start))))
}

impl Machine<'_> {
    /// グリフの命令の実行の始まりの状態。白黒の描画には無い。互換の幅の ClearType の単純なグリフだけが点を寄せる。
    pub(super) fn starting_glyph(&self) -> Option<Glyph> {
        let linked = !self.composite && matches!(self.raster, Raster::ClearType(_));
        self.raster.subpixel().then(|| Glyph::starting(self.knots.len(), linked))
    }

    /// 横へ射影する、ClearType の字の命令の実行中か。
    pub(super) const fn subpixel_across(&self) -> bool {
        self.glyph.is_some() && self.state.projection.x != 0
    }

    /// 記憶域の番号 `at` が、この実行では 0 と読める所か。
    pub(super) fn reads_zero(&self, at: usize) -> bool {
        at == SPACING && self.glyph.is_some() && spaces_letters(|function| self.functions.get(&function).copied())
    }

    /// 丸め方の丸め。横へ射影する実行では 1/16 画素の升目 (半分は上) で丸める。
    pub(super) fn rounded(&self, value: i64) -> Option<i64> {
        if !self.subpixel_across() {
            return self.state.round.of(value);
        }
        let fine = self.state.round.of(value.checked_mul(GRID)?)?;
        Some(fine.checked_mul(2)?.checked_add(GRID)?.div_euclid(GRID.checked_mul(2)?))
    }

    /// CVT に寄せる幅の上限。横へ射影する実行では 1/16。
    pub(super) const fn cut_in(&self) -> i64 {
        if self.subpixel_across() { self.state.cut_in / GRID } else { self.state.cut_in }
    }

    /// 最小の距離。横へ射影する実行では半分。
    pub(super) const fn minimum(&self) -> i64 {
        if self.subpixel_across() { self.state.minimum / 2 } else { self.state.minimum }
    }

    /// 送り幅の端の点を置く、大きさを掛けた座標 `first` を丸めた座標: 1/16 画素の境。
    pub(super) fn fine_side(first: i64) -> Option<i64> {
        scaled(first, 1, SIXTEENTH)?.checked_mul(SIXTEENTH)
    }

    /// 部品の測り方を持たない複合のグリフの送り幅の端 `units` の [元の位置, 画素の境 (自然な測り方は 1/16 画素) に丸めた今の位置]。
    pub(super) fn composite_side(&self, units: i64) -> Option<[i64; 2]> {
        let first = scaled(units, self.ppem.wide.checked_mul(PIXEL)?, self.upm)?;
        Some([first, if self.raster == Raster::Natural { Machine::fine_side(first)? } else { scaled(first, 1, PIXEL)?.checked_mul(PIXEL)? }])
    }

    /// 寄せる前の送り幅の始まりを SHPIX が横へ動かすなら、始まりの代わりに終わりを動かして比を直し、真を答える。
    pub(super) fn widens(&mut self, point: usize, by: i64) -> Option<bool> {
        let pending = self.glyph.as_ref().is_some_and(|glyph| !glyph.adjusted);
        if !pending || self.state.freedom.x == 0 || self.ends.last() != Some(&point) {
            return Some(false);
        }
        let Raster::ClearType(ratio) = self.raster else { return Some(false) };
        let (start, end) = (self.knots.get(point)?.now.wide, self.knots.get(point.checked_add(1)?)?.now.wide);
        let linear = end.checked_sub(start)?;
        let Some(widened) = ratio.widened(linear, by) else { return Some(true) };
        self.raster = Raster::ClearType(widened);
        let knot = self.knots.get_mut(point.checked_add(1)?)?;
        knot.now.wide = knot.now.wide.checked_add(by)?;
        Some(true)
    }

    /// SHPIX が点 `point` (区域 zp2) を動かすか。大きさごとに点をずらす関数の中では、横へ射影せず、複合のグリフの全体の命令か
    /// 縦に触った点のときだけ。
    pub(super) fn pushes(&self, point: usize) -> Option<bool> {
        let Some(glyph) = &self.glyph else { return Some(true) };
        if glyph.deltas == 0 {
            return Some(true);
        }
        Some(self.state.projection.x == 0 && (self.composite || self.knot(2, point)?.touched.tall))
    }

    /// DELTAP が点 `point` (区域 zp0) を動かすか。ClearType の字では横へ射影せず、複合のグリフの全体の命令か縦に触った点で、
    /// IUP を両方向とも実行する前だけ。
    pub(super) fn nudges(&self, point: usize) -> Option<bool> {
        let Some(glyph) = &self.glyph else { return Some(true) };
        if glyph.filled_across && glyph.filled_up {
            return Some(false);
        }
        Some(self.state.projection.x == 0 && (self.composite || self.knot(0, point)?.touched.tall))
    }
}
