//! 親が LVN_KEYDOWN に答えた後の一覧の動き (Windows 実機 guest/listtype.golden と listpage.golden)。

use super::{Held, Key, Swallow};

const VK_RETURN: u32 = 0x0D;

/// 打った字を消す移るキー (VK_PRIOR から VK_DOWN)。
const NAVIGATION: core::ops::RangeInclusive<u32> = 0x21..=0x28;

/// 親の答えを受けたキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notified {
    /// 仮想キー。
    pub vk: u32,
    /// 押されていた修飾キー。
    pub held: Held,
    /// 親が 0 でない値を返したか。
    pub taken: bool,
    /// 項目の無い一覧か。
    pub empty: bool,
}

/// 一覧がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// 何もしない。
    Nothing,
    /// NM_RETURN と LVN_ITEMACTIVATE を送る。
    Activate,
    /// キーの動きをする。
    Press(Key),
}

/// 親の答えを受けた後の、受け流す文字の数と、打った字を消すかと、動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct After {
    /// 受け流す文字。
    pub swallow: Swallow,
    /// 打った字を消すか。
    pub forget_typed: bool,
    /// 動き。
    pub reaction: Reaction,
}

/// 親が LVN_KEYDOWN に答えた後。親が 0 でない値を返せば何もせず、キーの文字を受け流す。
///
/// # 契約
/// - 後: 受け流す数は [`Swallow::answered`] で、打った字は移るキーを受けたときだけ消す @test(a_taken_key_only_swallows_its_character) @test(sake::guests listtype::the_default_host_matches_windows)
#[must_use]
pub fn notified(swallow: Swallow, Notified { vk, held, taken, empty }: Notified) -> After {
    if taken {
        return After { swallow: swallow.answered(vk, held), forget_typed: false, reaction: Reaction::Nothing };
    }
    let reaction = if vk == VK_RETURN && !empty {
        Reaction::Activate
    } else {
        match Key::of(vk) {
            Some(key) => Reaction::Press(key),
            None => Reaction::Nothing,
        }
    };
    After { swallow, forget_typed: NAVIGATION.contains(&vk), reaction }
}
