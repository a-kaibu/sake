//! DrawText のタブ: 間隔と、DT_EXPANDTABS の有無による扱い。

use super::{Advance, wrap};

/// タブの間隔。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStep(i32);

impl TabStep {
    /// 平均の文字の幅 (tmAveCharWidth) が `average` の書体のタブの間隔 (8 倍)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 8 倍 @test(the_tab_step_is_eight_letters)
    #[must_use]
    pub const fn of(average: i32) -> Option<TabStep> {
        match average.checked_mul(8) {
            Some(step) => Some(TabStep(step)),
            None => None,
        }
    }

    /// `pixels` 画素ごとのタブの間隔。
    #[must_use]
    pub const fn pixels(pixels: i32) -> TabStep {
        TabStep(pixels)
    }

    /// 行の頭から `at` 画素の所のタブの行き先。
    ///
    /// # 契約
    /// - 拒む: `at` が負か間隔が正でないか 32 ビットに収まらなければ `None`
    /// - 後: `at` より大きい最小の間隔の倍数 @kani(user_draw_text_tab)
    #[must_use]
    pub const fn after(self, at: i32) -> Option<i32> {
        let step = self.0;
        if at < 0 || step <= 0 {
            return None;
        }
        match at.checked_rem(step) {
            Some(past) => match step.checked_sub(past) {
                Some(rest) => at.checked_add(rest),
                None => None,
            },
            None => None,
        }
    }
}

/// DrawText のタブの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tabs {
    /// DT_EXPANDTABS: 次のタブの位置まで進む。
    Expanded,
    /// DT_EXPANDTABS 無し: 幅の無い、折り返せる空白 (guest/wrapnoexp.golden)。
    Bare,
}

impl Tabs {
    /// 旗 `flags` のタブの扱い。
    ///
    /// # 契約
    /// - 後: DT_EXPANDTABS があれば `Expanded` @test(a_bare_tab_has_no_width)
    #[must_use]
    pub const fn of(flags: u32) -> Tabs {
        if flags & 0x40 == 0 { Tabs::Bare } else { Tabs::Expanded }
    }

    /// 折り返さずに測るときのタブ。
    ///
    /// # 契約
    /// - 後: `Bare` は幅 0 の文字 @test(a_bare_tab_has_no_width)
    #[must_use]
    pub const fn advance(self) -> Advance {
        match self {
            Tabs::Expanded => Advance::Tab,
            Tabs::Bare => Advance::Letter(0),
        }
    }

    /// 折り返して測るときのタブ。
    ///
    /// # 契約
    /// - 後: `Bare` は幅 0 の空白 @test(a_bare_tab_has_no_width)
    #[must_use]
    pub const fn glyph(self) -> wrap::Glyph {
        match self {
            Tabs::Expanded => wrap::Glyph::Tab,
            Tabs::Bare => wrap::Glyph::Letter(0, wrap::Class::Blank),
        }
    }
}
