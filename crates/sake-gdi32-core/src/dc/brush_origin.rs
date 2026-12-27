//! ブラシの原点: GetBrushOrgEx の答えと、模様と網かけのブラシを実際に並べる原点。
//!
//! 二つは普段は同じだが、DC へ別のビットマップを選ぶと並べる原点だけが (0, 0) に戻る (guest/brushorg.golden)。

use sake_save::Save;

/// DC のブラシの原点。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct BrushOrigin {
    told: [i32; 2],
    used: [i32; 2],
}

impl BrushOrigin {
    /// 作ったときの原点。
    pub const INITIAL: BrushOrigin = BrushOrigin { told: [0, 0], used: [0, 0] };

    /// 模様を並べる原点だけを装置の座標で `by` ずらした原点。
    ///
    /// # 契約
    /// - 後: GetBrushOrgEx の答えは同じで、並べる原点は `by` だけ進む @test(a_displaced_brush_tiles_from_the_moved_origin)
    #[must_use]
    pub const fn displaced(self, by: [i32; 2]) -> BrushOrigin {
        let ([x, y], [across, down]) = (self.used, by);
        BrushOrigin { told: self.told, used: [x.wrapping_add(across), y.wrapping_add(down)] }
    }

    /// GetBrushOrgEx の答え。
    ///
    /// # 契約
    /// - 後: 最後に置いた原点 @kani(gdi_brush_origin)
    #[must_use]
    pub const fn told(self) -> [i32; 2] {
        self.told
    }

    /// 模様を並べる原点。
    ///
    /// # 契約
    /// - 後: 置いてから別のビットマップを選んでいなければ [`BrushOrigin::told`]、選んでいれば (0, 0) @kani(gdi_brush_origin)
    #[must_use]
    pub const fn used(self) -> [i32; 2] {
        self.used
    }

    /// `point` を置いた後の原点 (SetBrushOrgEx)。
    ///
    /// # 契約
    /// - 後: 今の答えと同じ値なら何も変わらず (並べる原点が (0, 0) に戻っていればそのまま)、違えば答えも並べる原点も `point` @kani(gdi_brush_origin) @test(sake::guests brushorg::the_default_host_matches_windows)
    #[must_use]
    pub const fn placed(self, point: [i32; 2]) -> BrushOrigin {
        let ([x, y], [old_x, old_y]) = (point, self.told);
        if x == old_x && y == old_y { self } else { BrushOrigin { told: point, used: point } }
    }

    /// DC へ別のビットマップを選んだ後の原点。
    ///
    /// # 契約
    /// - 後: 答えは変わらず、並べる原点は (0, 0) @kani(gdi_brush_origin) @test(sake::guests brushorg::the_default_host_matches_windows)
    #[must_use]
    pub const fn reselected(self) -> BrushOrigin {
        BrushOrigin { told: self.told, used: [0, 0] }
    }

    /// 保存した状態から戻した後の原点 (RestoreDC)。
    ///
    /// # 契約
    /// - 後: 保存する前に並べる原点を失っていても、二つとも保存した答え @kani(gdi_brush_origin) @test(sake::guests brushorg::the_default_host_matches_windows)
    #[must_use]
    pub const fn restored(self) -> BrushOrigin {
        BrushOrigin { told: self.told, used: self.told }
    }
}

#[cfg(kani)]
mod proofs;
