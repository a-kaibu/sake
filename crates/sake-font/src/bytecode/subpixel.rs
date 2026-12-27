//! ClearType の描画の命令の実行が、白黒の実行と違う所。
//!
//! 横へ射影する丸めは 1/16 画素の升目で行い、命令の点の横の関わり (どの点がどの点から置かれたか) を覚えて、IUP[x] の前 (無ければ
//! 命令の終わり) に、白黒の描画の送り幅と比例の送り幅の比に合わせて点を横へ寄せる。
//! 規則の出どころは project の測定の覚え (ClearType の命令の実行) で、CI の Windows の Microsoft Sans Serif の画素
//! (guest/shellglyphs.golden) と合う。

use sake_num::{Absent, OrAbsent as _};

use super::vector::muldiv;
use super::{Knot, Machine, PHANTOMS, PIXEL, Ppem, Zone, scaled};

/// 命令の実行が向ける描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raster {
    /// 白黒の描画。
    Bilevel,
    /// ClearType の描画。比は実行する字の送り幅のもの。
    ClearType(Compatible),
}

/// 16.16 の 1。
const ONE_SIXTEEN: i64 = 1 << 16;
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

/// 白黒の描画の送り幅の、大きさを掛けただけの送り幅に対する比 (16.16)。点を横へ寄せる量を決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compatible(i64);

impl Compatible {
    /// em の単位の送り幅 `units` に大きさ `size` を掛けた、大きさを掛けただけの送り幅 (1/64 画素)。
    ///
    /// # 契約
    /// - 拒む: `upm` が 0 か、溢れれば `None`
    /// - 後: 送り幅に横の大きさを掛けた値 @test(the_compatible_ratio_is_one_for_equal_advances)
    #[must_use]
    pub fn linear(units: i64, size: Ppem, upm: u16) -> Option<i64> {
        scaled(units, i64::from(size.wide).checked_mul(PIXEL)?, i64::from(upm))
    }

    /// 大きさを掛けただけの送り幅が `linear` (1/64 画素)、白黒の描画の送り幅が `pixels` 画素の字の比。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: `linear` が 0 なら 1、他は二つの送り幅の 16.16 の比 @test(the_compatible_ratio_is_one_for_equal_advances)
    #[must_use]
    pub fn of(linear: i64, pixels: u16) -> Option<Compatible> {
        if linear == 0 {
            return Some(Compatible(ONE_SIXTEEN));
        }
        muldiv(i64::from(pixels).checked_mul(PIXEL)?, ONE_SIXTEEN, linear).map(Compatible)
    }

    /// 比と 1 との差に `x` を掛けて `over` で割る。
    fn apart(self, x: i64, over: i64) -> Option<i64> {
        muldiv(x, self.0.checked_sub(ONE_SIXTEEN)?, ONE_SIXTEEN.checked_mul(over)?)
    }

    /// 送り幅の終わりを `by` だけ動かした後の比 (`linear` は動かす前の送り幅)。
    fn widened(self, linear: i64, by: i64) -> Option<Compatible> {
        let now = linear.checked_add(by)?;
        if now <= 0 {
            return None;
        }
        muldiv(self.0, linear, now).map(Compatible)
    }
}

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

    /// 点の並び `points` の関わりを覚える実行か: 横へ射影する、寄せる字の、字の区域の輪郭の点と送り幅の点。
    fn linkable(&self, points: &[usize]) -> bool {
        let Some(glyph) = &self.glyph else { return false };
        let Some(end) = self.ends.last() else { return false };
        self.state.projection.x != 0 && self.state.zones == [Zone::Glyph; 3] && points.iter().all(|&point| point < glyph.links.len() && point < end.saturating_add(PHANTOMS))
    }

    /// 点 `from` が、関わりをたどって点 `to` から置かれているか。
    fn descends(&self, from: usize, to: usize) -> bool {
        let Some(glyph) = &self.glyph else { return false };
        let mut seen = vec![false; glyph.links.len()];
        let mut rest = vec![from];
        while let Some(at) = rest.pop() {
            let Some(link) = glyph.links.get(at) else { continue };
            let Some(visited) = seen.get_mut(at) else { continue };
            if std::mem::replace(visited, true) {
                continue;
            }
            match link.parents {
                Parents::None => {}
                Parents::One(one) if one == to => return true,
                Parents::One(one) => rest.push(one),
                Parents::Two(one, two) if one == to || two == to => return true,
                Parents::Two(one, two) => rest.extend([one, two]),
            }
        }
        false
    }

    fn link_at(&mut self, point: usize) -> Option<&mut Link> {
        self.glyph.as_mut()?.links.get_mut(point)
    }

    fn link_of(&self, point: usize) -> Option<Link> {
        self.glyph.as_ref()?.links.get(point).copied()
    }

    /// 点 `point` が点 `base` から置かれた。`thick` なら二点は太さの両側。
    pub(super) fn link(&mut self, base: usize, point: usize, thick: bool) -> Option<()> {
        if base == point || !self.linkable(&[base, point]) {
            return Some(());
        }
        if self.descends(base, point) {
            self.link_at(point)?.cyclic = true;
        } else if self.link_of(point)?.parents == Parents::None {
            // 同じ元の横の位置の親は、その親へ遡る。
            let mut parent = base;
            for _ in 0..CHAIN {
                let next = match self.link_of(parent)?.parents {
                    Parents::One(one) | Parents::Two(one, _) => one,
                    Parents::None => break,
                };
                if self.knots.get(next)?.units.wide != self.knots.get(parent)?.units.wide {
                    break;
                }
                parent = next;
            }
            self.link_at(point)?.parents = Parents::One(parent);
        }
        let of_base = self.link_of(base)?;
        if thick && of_base.partner.is_none() && self.link_of(point)?.partner != Some(base) {
            let paired = match of_base.parents {
                Parents::One(one) | Parents::Two(one, _) => self.link_of(one)?.partner == Some(base),
                Parents::None => false,
            };
            if paired {
                self.link_at(point)?.cyclic = true;
            } else {
                self.link_at(base)?.partner = Some(point);
            }
        }
        Some(())
    }

    /// 点 `point` が点 `one` と `two` の間に置かれた。
    pub(super) fn between(&mut self, point: usize, one: usize, two: usize) -> Option<()> {
        if point == one || point == two || one == two || !self.linkable(&[point, one, two]) {
            return Some(());
        }
        if self.descends(one, point) || self.descends(two, point) {
            self.link_at(point)?.cyclic = true;
        } else if self.link_of(point)?.parents == Parents::None {
            self.link_at(point)?.parents = Parents::Two(one, two);
        }
        Some(())
    }

    /// 点 `point` を、基準の点 `base` の高さに揃えるように置いた: 向きを決めた二点の間なら二点の間に、他は `base` から。
    pub(super) fn along(&mut self, base: usize, point: usize) -> Option<()> {
        let line = self.glyph.as_ref().and_then(|glyph| glyph.line);
        if let Some((one, two)) = line.filter(|_| self.linkable(&[point])) {
            let across = |at: usize| Some(self.knots.get(at)?.units.wide);
            let (x, u, v) = (across(point)?, across(one)?, across(two)?);
            if x >= u.min(v) && x <= u.max(v) {
                return self.between(point, one, two);
            }
        }
        self.link(base, point, false)
    }

    /// MIRP と MSIRP の二点が太さの両側か。`distance_type` は MIRP の命令の下 2 ビット (MSIRP は 0)。
    ///
    /// 別の輪郭の二点と、同じ輪郭の離れた二点は、距離の種類が 1 (黒) なら太さ。同じ輪郭の隣り合う二点は、両方の角の曲がる向きが同じで、辺が縦寄りでなく、
    /// 角の向きが輪郭の向きと合うとき。
    pub(super) fn is_thick(&self, from: usize, to: usize, distance_type: u8) -> Option<bool> {
        if !self.linkable(&[from, to]) {
            return Some(false);
        }
        let contour = |point: usize| self.ends.iter().position(|&end| point < end);
        let (Some(one), Some(two)) = (contour(from), contour(to)) else { return Some(false) };
        if one != two {
            return Some(distance_type == 1);
        }
        let start = match one.checked_sub(1) {
            Some(before) => *self.ends.get(before)?,
            None => 0,
        };
        let last = self.ends.get(one)?.checked_sub(1)?;
        let next = |at: usize| if at == last { Some(start) } else { at.checked_add(1) };
        let previous = |at: usize| if at == start { Some(last) } else { at.checked_sub(1) };
        if Some(to) != next(from) && Some(to) != previous(from) {
            return Some(distance_type == 1);
        }
        let units = |at: usize| self.knots.get(at).map(|knot: &Knot| knot.units);
        let cross = |a: i64, b: i64, c: i64, d: i64| a.checked_mul(d)?.checked_sub(b.checked_mul(c)?);
        let turns = |at: usize| {
            let (p, q, r) = (units(previous(at)?)?, units(at)?, units(next(at)?)?);
            Some(cross(q.wide.checked_sub(p.wide)?, q.tall.checked_sub(p.tall)?, r.wide.checked_sub(q.wide)?, r.tall.checked_sub(q.tall)?)? < 0)
        };
        let turn = turns(from)?;
        if turn != turns(to)? {
            return Some(false);
        }
        let (a, b) = (units(from)?, units(to)?);
        if b.wide.checked_sub(a.wide)?.checked_abs()?.checked_mul(2)? < b.tall.checked_sub(a.tall)?.checked_abs()? {
            return Some(false);
        }
        let mut area = 0i64;
        for at in start..=last {
            let (p, q) = (units(at)?, units(next(at)?)?);
            area = area.checked_add(cross(p.wide, p.tall, q.wide, q.tall)?)?;
        }
        Some((area >= 0) != turn)
    }

    /// 点を一度だけ、白黒の描画の送り幅に合わせて横へ寄せる。
    ///
    /// # 契約
    /// - 拒む: 関わりが [`CHAIN`] より深いか、溢れれば `None`
    /// - 後: 関わりの無い点は動かず、送り幅の終わりは比の分だけ動いた @test(sake::guests shellglyphs::the_default_host_matches_windows)
    pub(super) fn adjust_across(&mut self) -> Option<()> {
        let Raster::ClearType(ratio) = self.raster else { return Some(()) };
        let Some(glyph) = self.glyph.as_mut() else { return Some(()) };
        if glyph.links.is_empty() || std::mem::replace(&mut glyph.adjusted, true) {
            return Some(());
        }
        // 点の無い字 (空白) は送り幅の点だけ。
        let outline = self.ends.last().copied().absent(Absent::NotFound, 0);
        let points = outline.checked_add(PHANTOMS)?.min(glyph.links.len());
        let cyclic = glyph.links.get(..points)?.iter().any(|link| link.cyclic);
        for point in 0..points {
            self.shift_of(point, ratio, cyclic, 0)?;
        }
        Some(())
    }

    /// 点 `point` を寄せる量 (まだなら寄せる)。寄せる途中の点 (関わりの輪) は 0。
    fn shift_of(&mut self, point: usize, ratio: Compatible, cyclic: bool, depth: usize) -> Option<i64> {
        let link = self.link_of(point)?;
        if link.visiting {
            return Some(0);
        }
        if let Some(shifted) = link.shifted {
            return Some(shifted);
        }
        (depth < CHAIN).then_some(())?;
        self.link_at(point)?.visiting = true;
        let shifted = self.settle(point, ratio, cyclic, depth.checked_add(1)?);
        self.link_at(point)?.visiting = false;
        shifted
    }

    /// [`Machine::shift_of`] の、まだ寄せていない点。
    fn settle(&mut self, point: usize, ratio: Compatible, cyclic: bool, depth: usize) -> Option<i64> {
        let link = self.link_of(point)?;
        let end = self.ends.last().copied().absent(Absent::NotFound, 0);
        let x = self.knots.get(point)?.now.wide;
        let side = point >= end && point <= end.checked_add(1)?;
        let inherited = if side {
            ratio.apart(x, 1)?
        } else {
            match link.parents {
                Parents::Two(one, two) => {
                    let (first, second) = (self.shift_of(one, ratio, cyclic, depth)?, self.shift_of(two, ratio, cyclic, depth)?);
                    if first == second {
                        first
                    } else {
                        let original = |at: usize| Some(self.knots.get(at)?.first.wide);
                        let (mut low, mut high, mut low_shift, mut high_shift) = (original(one)?, original(two)?, first, second);
                        if low >= high {
                            std::mem::swap(&mut low, &mut high);
                            std::mem::swap(&mut low_shift, &mut high_shift);
                        }
                        if low == high {
                            low_shift.checked_add(high_shift)? / 2
                        } else {
                            let here = original(point)?;
                            let weighted = high.checked_sub(here)?.checked_mul(low_shift)?.checked_add(here.checked_sub(low)?.checked_mul(high_shift)?)?;
                            weighted.checked_div(high.checked_sub(low)?)?
                        }
                    }
                }
                Parents::One(one) => self.shift_of(one, ratio, cyclic, depth)?,
                Parents::None => {
                    if cyclic {
                        ratio.apart(x, 1)?
                    } else {
                        0
                    }
                }
            }
        };
        // 親をたどる間に、相手の点がこの点を寄せ終えることがある。
        let link = self.link_of(point)?;
        if let Some(shifted) = link.shifted {
            return Some(shifted);
        }
        let free_partner = match link.partner {
            Some(partner) if !side && self.link_of(partner)?.shifted.is_none() => Some(partner),
            Some(_) | None => None,
        };
        let shifted = if let Some(partner) = free_partner {
            let value = if matches!(link.parents, Parents::Two(..)) {
                inherited
            } else {
                let sum = self.knots.get(partner)?.now.wide.checked_add(self.knots.get(point)?.now.wide)?;
                ratio.apart(sum, 2)?
            };
            self.push_across(point, value)?;
            self.push_across(partner, value)?;
            self.link_at(partner)?.shifted = Some(value);
            value
        } else {
            let value = match link.parents {
                Parents::One(one) if cyclic && self.knots.get(point)?.first.wide != self.knots.get(one)?.first.wide => ratio.apart(x, 1)?,
                Parents::None | Parents::One(_) | Parents::Two(..) => inherited,
            };
            if link.parents != Parents::None {
                self.push_across(point, value)?;
            }
            value
        };
        self.link_at(point)?.shifted = Some(shifted);
        Some(shifted)
    }

    fn push_across(&mut self, point: usize, by: i64) -> Option<()> {
        let knot = self.knots.get_mut(point)?;
        knot.now.wide = knot.now.wide.checked_add(by)?;
        Some(())
    }
}
