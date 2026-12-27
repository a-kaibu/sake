//! DC に選んだフォント。

use sake_save::Save;

use crate::dc::Hgdi;

/// 選んだフォントを ClearType で使った跡。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Trace {
    /// 使っていない。
    Fresh,
    /// 使った。浅い面でも ClearType のまま。
    Kept,
    /// 使ったが、浅い面で ClearType のままかは、文字の並びと、他のフォントの前の使い方で変わる (docs/measured/gdi32.md)。
    Unsettled,
}

/// DC に選んだフォントと、選んでから ClearType で使ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChosenFont {
    /// 選んでいるフォント。
    handle: Hgdi,
    /// ClearType で使った跡。
    pub trace: Trace,
}

impl ChosenFont {
    /// 選んだばかりのフォント。
    ///
    /// # 契約
    /// - 後: まだ使っていない `handle` @test(sake::guests textkeep::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(handle: Hgdi) -> ChosenFont {
        ChosenFont { handle, trace: Trace::Fresh }
    }

    /// 選んでいるフォントのハンドル。
    ///
    /// # 契約
    /// - 後: 最後に選んだハンドル @test(sake::guests fontselect::the_default_host_matches_windows)
    #[must_use]
    pub const fn handle(self) -> Hgdi {
        self.handle
    }

    /// 次に `handle` を選んだフォント。
    ///
    /// # 契約
    /// - 後: 同じハンドルなら使った形は残り、違えばまだ使っていないフォント @test(sake::guests textkeep::the_default_host_matches_windows)
    #[must_use]
    pub fn chosen(self, handle: Hgdi) -> ChosenFont {
        if self.handle == handle { self } else { ChosenFont::new(handle) }
    }
}
