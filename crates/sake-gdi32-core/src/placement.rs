//! DC の写像とペンの位置 (guest/gdipath.golden)。
//!
//! 位置は普段は論理の点だが、ArcTo の後は弧の終わりの、画素の間の装置の点で、続く線はそこから引かれる。Windows は論理の点と
//! 装置の点の片方だけを正しく持ち、もう片方は要るときに求める。ArcTo の後、論理の点を求める前に写像を変えて線を引くと、論理の点の
//! 場所に残った 28.4 の装置の数をそのまま論理の点として読む。

use sake_save::Save;
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_raster::division::floor_div;
use sake_raster::gdi::figure::Spot;
use sake_raster::gdi::map::Mapping;
use sake_raster::geom::Point;

#[cfg(test)]
mod tests;

/// ペンの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Position {
    /// 論理の点。
    Logical([i32; 2]),
    /// 弧の終わりの装置の点。
    Landed {
        /// 28.4 の装置の点。
        at: Spot,
        /// 求めた論理の点。求める前なら `None`。
        logical: Option<[i32; 2]>,
        /// 着いてから写像を変えたか。
        remapped: bool,
    },
}

/// DC の写像とペンの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Placement {
    /// 論理の座標から装置の座標への写像。
    map: Mapping,
    /// ペンの位置。
    position: Position,
}

/// 線の始まりの点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// 写像で写す論理の点。
    Logical([i32; 2]),
    /// 28.4 の装置の点。
    Device(Spot),
}

impl Placement {
    /// 作ったときの写像と位置。
    pub const INITIAL: Placement = Placement { map: Mapping::INITIAL, position: Position::Logical([0, 0]) };

    /// 写像。
    #[must_use]
    pub const fn map(&self) -> &Mapping {
        &self.map
    }

    /// 論理の点での位置 (GetCurrentPositionEx の答え)。
    ///
    /// # 契約
    /// - 後: 弧の終わりなら、今の写像で装置の点を切り捨てた画素から求めたもの @test(sake::guests gdipath::the_default_host_matches_windows)
    #[must_use]
    pub fn logical(&self) -> [i32; 2] {
        match self.position {
            Position::Logical(logical) | Position::Landed { logical: Some(logical), .. } => logical,
            Position::Landed { at: (x, y), logical: None, .. } => {
                let (x, y) = (floor_div(x, 16), floor_div(y, 16));
                // 原点を動かすだけの写像では、単精度に入らない大きい点もそのまま戻る (guest/anglearc.golden の below)。
                if let Some(Point { x: across, y: down }) = self.map.shift() {
                    return [i32::clamped(x.saturating_sub(across)), i32::clamped(y.saturating_sub(down))];
                }
                let pixel = Point { x: i32::clamped(x), y: i32::clamped(y) };
                let Point { x, y } = self.map.to_logical(pixel).absent(Absent::NotFound, pixel);
                [x, y]
            }
        }
    }

    /// 論理の点での位置を求めて覚える。
    ///
    /// # 契約
    /// - 後: 答えは [`Placement::logical`] で、写像を変えても同じ @test(sake::guests gdipath::the_default_host_matches_windows)
    pub fn ask(&mut self) -> [i32; 2] {
        let found = self.logical();
        if let Position::Landed { logical, .. } = &mut self.position {
            *logical = Some(found);
        }
        found
    }

    /// 次の線の始まりの点。
    ///
    /// # 契約
    /// - 後: 弧の終わりなら装置の点。着いてから写像を変えていれば、求めてあった論理の点か、28.4 の装置の数そのものの論理の点 @test(sake::guests gdipath::the_default_host_matches_windows)
    #[must_use]
    pub fn start(&self) -> Start {
        match self.position {
            Position::Logical(logical) | Position::Landed { logical: Some(logical), remapped: true, .. } => Start::Logical(logical),
            Position::Landed { at: (x, y), logical: None, remapped: true } => Start::Logical([i32::clamped(x), i32::clamped(y)]),
            Position::Landed { at, remapped: false, .. } => Start::Device(at),
        }
    }

    /// 装置の座標を `by` だけずらした写像と位置。
    ///
    /// # 契約
    /// - 後: 写像は [`Mapping::displaced`]、弧の終わりの装置の点は `by` だけ進み、論理の点は同じ @test(a_displaced_placement_keeps_logical_points)
    #[must_use]
    pub fn displaced(mut self, by: sake_raster::geom::Point<i32>) -> Placement {
        self.map = self.map.displaced(by);
        if let Position::Landed { at: (x, y), .. } = &mut self.position {
            *x = x.saturating_add(i64::from(by.x).saturating_mul(16));
            *y = y.saturating_add(i64::from(by.y).saturating_mul(16));
        }
        self
    }

    /// 論理の点へ位置を移す。
    pub const fn reach(&mut self, logical: [i32; 2]) {
        self.position = Position::Logical(logical);
    }

    /// 弧の終わりの装置の点へ位置を移す。
    pub const fn land(&mut self, at: Spot) {
        self.position = Position::Landed { at, logical: None, remapped: false };
    }

    /// 写像を `change` で変える。答えは `change` の答えと、写し方が変わったか。
    ///
    /// # 契約
    /// - 後: 同じ写し方のままなら位置の読み方も同じ @test(sake::guests gdipath::the_default_host_matches_windows)
    pub fn remap<T>(&mut self, change: impl FnOnce(&mut Mapping) -> T) -> (T, bool) {
        let settled = |mut map: Mapping| {
            map.settle();
            map
        };
        let before = settled(self.map);
        let answer = change(&mut self.map);
        let turned = settled(self.map) != before;
        if let Position::Landed { remapped, .. } = &mut self.position {
            *remapped |= turned;
        }
        (answer, turned)
    }
}
