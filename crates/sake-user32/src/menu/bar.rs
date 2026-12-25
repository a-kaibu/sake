//! メニューの行としての状態と、UAHMENU の旗。

use sake_save::Save;

/// メニューの行としての状態。Windows 実機 (guest/menu.golden・menuicon.golden・showframed.golden) の UAHMENU の旗は、
/// 枠の処理 (WM_NCCALCSIZE・描く) ではいつも [`BAR_BASE`]、一度並べた後は [`BAR_LAID_OUT`] も、非活性の色で描いた後は
/// [`BAR_INACTIVE`] も立つ。GetMenuItemRect が忘れた行を並べ直すときは [`BAR_BASE`] が立たない (guest/killmenu.golden)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Bar {
    /// メニューの行として一度並べたか (WM_UAHINITMENU の後、WM_UAHMEASUREMENUITEM の前に立つ)。
    #[save(1)]
    pub laid_out: bool,
    /// 最後に非活性の色で描いたか。
    #[save(2)]
    pub inactive: bool,
}

/// UAHMENU の旗の、枠の処理 (WM_NCCALCSIZE・描く) で立つ印。
const BAR_BASE: u32 = 0x0200;
/// UAHMENU の旗の、一度並べた印。
const BAR_LAID_OUT: u32 = 0x0800;
/// UAHMENU の旗の、非活性の色で描いた印。
const BAR_INACTIVE: u32 = 0x0010;

impl Bar {
    /// UAHMENU の旗。
    ///
    /// # 契約
    /// - 後: [`BAR_BASE`] に、並べていれば [`BAR_LAID_OUT`]、非活性で描いていれば [`BAR_INACTIVE`] を足したもの @test(sake::guests menuicon::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn flags(self) -> u32 {
        BAR_BASE | if self.laid_out { BAR_LAID_OUT } else { 0 } | if self.inactive { BAR_INACTIVE } else { 0 }
    }

    /// GetMenuItemRect が忘れた行を並べ直すときの UAHMENU の旗 (Windows 実機 guest/killmenu.golden: 並べた後で、
    /// 活性の色の行は [`BAR_LAID_OUT`] だけ)。
    ///
    /// # 契約
    /// - 拒む: 並べていないか、非活性の色で描いた行 (測っていない状態) は `None`
    /// - 後: [`BAR_LAID_OUT`] @test(sake::guests killmenu::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::sig(fn(Bar) -> Option<u32{v: v == 0x800}>)]
    pub const fn relaid_flags(self) -> Option<u32> {
        if self.laid_out && !self.inactive { Some(BAR_LAID_OUT) } else { None }
    }
}
