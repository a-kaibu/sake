//! 太さと間を保つ、点のつながりの調べ方。

use super::*;

impl Machine<'_> {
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

    pub(super) fn link_at(&mut self, point: usize) -> Option<&mut Link> {
        self.glyph.as_mut()?.links.get_mut(point)
    }

    pub(super) fn link_of(&self, point: usize) -> Option<Link> {
        self.glyph.as_ref()?.links.get(point).copied()
    }

    /// 点 `point` が点 `base` から置かれた。`thick` なら二点は太さの両側。
    pub(in crate::bytecode) fn link(&mut self, base: usize, point: usize, thick: bool) -> Option<()> {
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
    pub(in crate::bytecode) fn between(&mut self, point: usize, one: usize, two: usize) -> Option<()> {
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
    pub(in crate::bytecode) fn along(&mut self, base: usize, point: usize) -> Option<()> {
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
    pub(in crate::bytecode) fn is_thick(&self, from: usize, to: usize, distance_type: u8) -> Option<bool> {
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
}
