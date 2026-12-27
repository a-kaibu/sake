//! 受け流す文字の数 ([`super`])。

use sake_save::Save;

use super::{Held, Key};

/// 一覧が受け流す文字の数。
///
/// 数は Ctrl を押した空白の WM_KEYDOWN と、親が LVN_KEYDOWN に 0 でない値を返した WM_KEYDOWN ごとに一つ増える (両方でも一つ)。
/// Ctrl と空白は、親の答えにもフォーカスの有無にも依らない。数が残る間の WM_CHAR は、どの文字でも何もせず TRUE を返して一つ
/// 減らす (Windows 実機 guest/listpage.golden・listtype.golden)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Swallow(u32);

impl Swallow {
    /// 仮想キー `vk` の WM_KEYDOWN を受けた後の数。
    ///
    /// # 契約
    /// - 後: Ctrl を押した空白だけが一つ増やす @test(each_control_space_swallows_one_character) @test(sake::guests listpage::the_default_host_matches_windows)
    #[must_use]
    pub fn pressed(self, vk: u32, held: Held) -> Swallow {
        if held.control && Key::of(vk) == Some(Key::Space) { Swallow(self.0.saturating_add(1)) } else { self }
    }

    /// 仮想キー `vk` の LVN_KEYDOWN に親が 0 でない値を返した後の数。
    ///
    /// # 契約
    /// - 後: [`Swallow::pressed`] が数えた Ctrl と空白は変えず、他は一つ増やす @test(an_answered_key_swallows_one_character_once) @test(sake::guests listtype::the_default_host_matches_windows)
    #[must_use]
    pub fn answered(self, vk: u32, held: Held) -> Swallow {
        if held.control && Key::of(vk) == Some(Key::Space) { self } else { Swallow(self.0.saturating_add(1)) }
    }

    /// WM_CHAR を一つ受け流すなら、その後の数。
    ///
    /// # 契約
    /// - 後: 残りがあれば一つ減らした数、無ければ `None` @test(each_control_space_swallows_one_character)
    #[must_use]
    pub const fn taken(self) -> Option<Swallow> {
        match self.0.checked_sub(1) {
            Some(left) => Some(Swallow(left)),
            None => None,
        }
    }
}
