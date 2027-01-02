//! SetGestureConfig (user32)。受けるジェスチャーの設定を確かめる。触れる装置の無い機械では知らせは来ないので、
//! 受けた設定で変わる動きは無い。
//!
//! Windows 実機 (guest/touchask.golden) で測った: ウィンドウを先に確かめ、次に大きさ・数・番地、次に並びを見る。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Hwnd, Number};
use sake_winapi::guest::Ptr;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{CONFIG_SIZE, View, invalid, near};
use crate::stray::missing;

/// 一つの設定 (GESTURECONFIG)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// ジェスチャーの番号 (GID)。0 は全て。
    pub id: u32,
    /// 受けたい動き。
    pub want: u32,
    /// 止めたい動き。
    pub block: u32,
}

/// 番号 `id` の設定に書ける旗。無い番号は `None`。
const fn known_flags(id: u32) -> Option<u32> {
    match id {
        0 | 3 | 5..=7 => Some(0x1),
        1 | 2 => Some(0),
        4 => Some(0x1F),
        _ => None,
    }
}

impl Config {
    /// 一つで渡したときに受けるか。
    ///
    /// # 契約
    /// - 後: 番号の旗の外の旗、受けると止めるの重なり、無い番号、旗の無い「全て」は偽 @test(one_config_takes_only_its_own_flags) @test(sake::guests touchask::the_default_host_matches_windows)
    #[must_use]
    pub const fn accepted(self) -> bool {
        let Some(known) = known_flags(self.id) else { return false };
        let asked = self.want | self.block;
        asked & !known == 0 && self.want & self.block == 0 && (self.id != 0 || asked != 0)
    }
}

/// 二つ以上の設定を並べて渡すときの、ここまでに見た番号。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen(u32);

impl Seen {
    /// `config` を並びに加える。受けない設定・同じ番号の二つ目・他と並べた「全て」は `None`。
    ///
    /// # 契約
    /// - 後: 受ける設定で番号が新しく、一つだけで渡すか番号が 0 でないときだけ `Some` @test(a_list_takes_each_id_once) @test(sake::guests touchask::the_default_host_matches_windows)
    #[must_use]
    pub const fn with(self, config: Config, count: u32) -> Option<Self> {
        if !config.accepted() || (count > 1 && config.id == 0) {
            return None;
        }
        let bit = 1 << config.id;
        if self.0 & bit != 0 { None } else { Some(Self(self.0 | bit)) }
    }
}

/// `SetGestureConfig`。並びは番号が重ならないので、読むのは番号の数 (8) を一つ超えるまで。
///
/// # 契約
/// - 拒む: [`missing`] の拒むハンドルと、読めない番地は `Halt`
/// - 後: 表に無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、大きさが 12 でないか、数が 0 か、番地が NULL か、[`Seen::with`] の受けない設定があれば ERROR_INVALID_PARAMETER で FALSE。他は TRUE @test(a_config_list_is_answered_from_memory) @test(sake::guests touchask::the_default_host_matches_windows)
pub fn set_gesture_config(mut view: View<'_>, (hwnd, _reserved, count, configs, size): (Hwnd, Number, Number, Ptr, Number)) -> Result<Answer, Halt> {
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, FALSE);
    }
    if size.0 != CONFIG_SIZE || count.0 == 0 || configs == Ptr::new(0) {
        return Ok(invalid());
    }
    let mut seen = Seen::default();
    let mut at = near(configs)?;
    for _ in 0..count.0 {
        let [id, want, block] = view.guest.words::<3>(at)?;
        let Some(next) = seen.with(Config { id, want, block }, count.0) else { return Ok(invalid()) };
        seen = next;
        at = at.wrapping_add(CONFIG_SIZE);
    }
    Ok(Answer::new(TRUE))
}
