//! 他の DLL へ貸すメモリ DC。

use sake_save::Save;

use super::Hgdi;

/// 他の DLL の面の画素を描く先にする、貸したメモリ DC。写せないので、返せるのは一度だけ。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Lent {
    /// DC。
    dc: Hgdi,
    /// 初めに選んだ、面の画素のビットマップ。
    bitmap: Hgdi,
}

impl Lent {
    /// DC `dc` と、それが初めに選んだ面の画素のビットマップ `bitmap`。
    #[must_use]
    pub const fn new(dc: Hgdi, bitmap: Hgdi) -> Self {
        Lent { dc, bitmap }
    }

    /// 貸した DC。
    #[must_use]
    pub const fn dc(&self) -> Hgdi {
        self.dc
    }

    /// 面の画素のビットマップ。
    #[must_use]
    pub const fn bitmap(&self) -> Hgdi {
        self.bitmap
    }

    /// ゲストへ渡すハンドル。
    ///
    /// # 契約
    /// - 後: 貸した DC のハンドル @test(sake::guests dddc::the_default_host_matches_windows)
    #[must_use]
    pub const fn handle(&self) -> u32 {
        self.dc.0
    }
}
