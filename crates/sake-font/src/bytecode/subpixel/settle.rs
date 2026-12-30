//! 横の動きを、つながりに沿って落ち着かせる。

use super::*;

impl Machine<'_> {
    /// 点を一度だけ、白黒の描画の送り幅に合わせて横へ寄せる。
    ///
    /// # 契約
    /// - 拒む: 関わりが [`CHAIN`] より深いか、溢れれば `None`
    /// - 後: 関わりの無い点は動かず、送り幅の終わりは比の分だけ動いた @test(sake::guests shellglyphs::the_default_host_matches_windows)
    pub(in crate::bytecode) fn adjust_across(&mut self) -> Option<()> {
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
