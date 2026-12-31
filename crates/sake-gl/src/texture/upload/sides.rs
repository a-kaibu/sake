//! 画像の辺に受け付ける長さ。

use crate::state::Groups;

/// 画像の辺に受け付ける長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sides {
    /// 2 の累乗だけ (GDI Generic の 1.1)。
    Powers,
    /// どの長さも (ドライバーのある機械の 2.x。guest/gl2npot.golden)。
    Any,
}

impl Groups {
    /// この文脈が画像の辺に受け付ける長さ。
    ///
    /// # 契約
    /// - 後: ドライバーのある機械の文脈はどの長さも @test(sake::guests gl2npot::the_default_host_matches_windows)
    pub(crate) const fn sides(&self) -> Sides {
        if self.exact { Sides::Any } else { Sides::Powers }
    }
}
