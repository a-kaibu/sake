//! 一覧を動かすキーと、受け流す文字の数 ([`super`])。

use sake_save::Save;

use super::Held;

/// 一覧を動かすキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Key {
    /// 上。
    #[save(1)]
    Up,
    /// 下。
    #[save(2)]
    Down,
    /// 先頭へ。
    #[save(3)]
    Home,
    /// 終わりへ。
    #[save(4)]
    End,
    /// 左と右 (レポート表示では同じ)。
    #[save(5)]
    Side,
    /// 空白。
    #[save(6)]
    Space,
    /// ページを上へ。
    #[save(7)]
    PageUp,
    /// ページを下へ。
    #[save(8)]
    PageDown,
}

impl Key {
    /// 仮想キー `vk` のキー。項目の状態を変えないキーは `None`。
    ///
    /// # 契約
    /// - 後: 矢印と Home・End・PageUp・PageDown・空白だけが `Some` @test(only_the_moving_keys_and_space_change_states)
    #[must_use]
    pub const fn of(vk: u32) -> Option<Key> {
        match vk {
            0x20 => Some(Key::Space),
            0x21 => Some(Key::PageUp),
            0x22 => Some(Key::PageDown),
            0x23 => Some(Key::End),
            0x24 => Some(Key::Home),
            0x25 | 0x27 => Some(Key::Side),
            0x26 => Some(Key::Up),
            0x28 => Some(Key::Down),
            _ => None,
        }
    }
}

/// Ctrl と空白の後で、一覧が受け流す文字の数。
///
/// 数は Ctrl を押した空白の WM_KEYDOWN ごとに一つ増える。親が LVN_KEYDOWN に何を返しても、フォーカスが無くても同じ。数が
/// 残る間の WM_CHAR は、どの文字でも何もせず TRUE を返して一つ減らす。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Swallow(#[save(1)] u32);

impl Swallow {
    /// 仮想キー `vk` の WM_KEYDOWN を受けた後の数。
    ///
    /// # 契約
    /// - 後: Ctrl を押した空白だけが一つ増やす @test(each_control_space_swallows_one_character) @test(sake::guests listpage::the_default_host_matches_windows)
    #[must_use]
    pub fn pressed(self, vk: u32, held: Held) -> Swallow {
        if held.control && Key::of(vk) == Some(Key::Space) { Swallow(self.0.saturating_add(1)) } else { self }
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
