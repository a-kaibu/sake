//! 置いた結果で現れたスクロールバー。

use super::{Settled, Side};

impl Settled {
    /// 様式 `before` に無かったスクロールバーが現れたか。
    ///
    /// # 契約
    /// - 後: 後の様式の WS_HSCROLL か WS_VSCROLL のうち `before` に無いものがある @test(the_bar_appears_only_when_its_style_is_new)
    #[must_use]
    pub const fn shows_new_bar(&self, before: u32) -> bool {
        self.style & !before & (Side::Horizontal.style() | Side::Vertical.style()) != 0
    }
}
