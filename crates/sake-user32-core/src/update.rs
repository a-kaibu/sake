//! ウィンドウの更新の領域と、それを新しい入力 (QS_PAINT) として見たか。
//!
//! Windows 実機 (guest/inputstate.golden の paint) で測った規則: 描き直しの新しい印は、更新の領域が空から空でなくなったときだけ立つ。
//! 空でない領域へ足しても (paint.second)、見た後で足しても立たず、空にしてから足せば立つ (paint.third)。
//! 領域を変える口をこの型の関数だけにして、どこで変えても印が合うようにする。

use sake_save::Save;
use core::ops::Deref;

use sake_gdi32_core::surface::{Area, Region};

/// 更新の領域 (クライアントの座標)。読むのは領域と同じ。`owed` は、大きさを替えて領域が空になった後も待っている WM_PAINT
/// (Windows 実機 guest/movedirty.golden の flat)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Update {
    region: Region,
    fresh: bool,
    owed: bool,
}

impl Update {
    /// 領域に矩形 `area` を足す。
    ///
    /// # 契約
    /// - 後: 前の点と `area` の点の和。空から空でなくなれば新しい @test(an_update_is_new_once_until_it_empties)
    pub fn add(&mut self, area: Area) {
        let empty = self.region.is_empty();
        self.region.add(area);
        self.fresh = became(empty, self.region.is_empty(), self.fresh);
    }

    /// 領域を `region` に替える。
    ///
    /// # 契約
    /// - 後: `region` の点。空から空でなくなれば新しく、空なら新しくない @test(an_update_is_new_once_until_it_empties)
    pub fn replace(&mut self, region: Region) {
        self.fresh = became(self.region.is_empty(), region.is_empty(), self.fresh);
        self.region = region;
        self.owed = false;
    }

    /// 領域を `bounds` の中だけにする。空になっても、待っていた WM_PAINT は残る。
    ///
    /// # 契約
    /// - 後: 前の領域と `bounds` の重なり。前に待っていて空になれば [`Self::pending`] は真 @test(a_clipped_update_still_owes_a_paint)
    pub fn clip(&mut self, bounds: &Region) {
        let waited = self.pending();
        let mut inside = Region::default();
        for area in bounds.areas() {
            for part in self.region.intersect(*area).areas() {
                inside.add(*part);
            }
        }
        self.fresh = became(self.region.is_empty(), inside.is_empty(), self.fresh);
        self.owed = waited && inside.is_empty();
        self.region = inside;
    }

    /// WM_PAINT を待っているか: 領域があるか、縮めて空になった領域の描き直しが残る。
    ///
    /// # 契約
    /// - 後: 上のとおり @test(a_clipped_update_still_owes_a_paint)
    #[must_use]
    pub const fn pending(&self) -> bool {
        self.owed || !self.region.is_empty()
    }

    /// 領域を空にして、前の領域を返す。
    ///
    /// # 契約
    /// - 後: 空で、新しくない。返すのは前の領域 @test(an_update_is_new_once_until_it_empties)
    pub fn take(&mut self) -> Region {
        self.fresh = false;
        self.owed = false;
        core::mem::take(&mut self.region)
    }

    /// まだ見ていない領域か (QS_PAINT の新しい印)。
    ///
    /// # 契約
    /// - 後: 空から空でなくなった後で [`Self::noticed`] をしていなければ真 @test(an_update_is_new_once_until_it_empties)
    #[must_use]
    pub const fn fresh(&self) -> bool {
        self.fresh
    }

    /// 見た (描き直しの印を降ろす)。
    ///
    /// # 契約
    /// - 後: 新しくない。領域は変えない @test(an_update_is_new_once_until_it_empties)
    pub const fn noticed(&mut self) {
        self.fresh = false;
    }
}

impl Deref for Update {
    type Target = Region;

    /// 領域そのもの。
    ///
    /// # 契約
    /// - 後: 領域 @test(an_update_is_new_once_until_it_empties)
    fn deref(&self) -> &Region {
        &self.region
    }
}

/// 領域が替わった後の新しさ: 前と後が空か (`was_empty`・`empty`) と、前の新しさ `fresh` から。
///
/// # 契約
/// - 後: 後が空なら偽、空から空でなくなれば真、他は前のまま @kani(user_update_becomes_new)
const fn became(was_empty: bool, empty: bool, fresh: bool) -> bool {
    !empty && (was_empty || fresh)
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use sake_geom::{Point, Size};
    use super::Update;
    use sake_gdi32_core::surface::{Area, Region};

    #[test]
    fn a_clipped_update_still_owes_a_paint() {
        let some = Area::at(Point { x: 1, y: 2 }, Size { width: 3, height: 4 });
        let mut update = Update::default();
        update.clip(&Region::default());
        assert!(!update.pending());
        update.add(some);
        update.clip(&Region::rect(some));
        assert!(update.pending() && !update.is_empty());
        update.clip(&Region::default());
        assert!(update.pending() && update.is_empty() && !update.fresh());
        update.take();
        assert!(!update.pending());
    }

    #[test]
    fn an_update_is_new_once_until_it_empties() {
        let (nothing, some) = (Area::at(Point { x: 3, y: 3 }, Size { width: 0, height: 5 }), Area::at(Point { x: 1, y: 2 }, Size { width: 3, height: 4 }));
        let mut update = Update::default();
        update.add(nothing);
        assert!(!update.fresh() && update.is_empty());
        update.add(some);
        assert!(update.fresh());
        update.noticed();
        update.add(Area::at(Point { x: 10, y: 10 }, Size { width: 2, height: 2 }));
        assert!(!update.fresh() && update.areas().len() == 2);
        update.replace(Region::rect(some));
        assert!(!update.fresh());
        assert_eq!(update.take(), Region::rect(some));
        assert!(update.is_empty() && !update.fresh());
        update.replace(Region::rect(some));
        assert!(update.fresh());
        update.replace(Region::default());
        assert!(!update.fresh());
    }
}
