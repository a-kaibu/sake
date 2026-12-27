//! 最後に取り出したメッセージの値。

use sake_geom::Point;
use sake_save::Save;

use crate::mapping::point_word;
use crate::message::TickCount;

/// スレッドが最後に取り出したメッセージの、MSG の外で尋ねる値。まだ取り出していなければどれも 0 (Windows 実機 guest/msgstate.golden の early)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Last {
    /// 時刻 (GetTickCount の値)。
    #[save(1)]
    pub time: u32,
    /// 位置 (下位の語が横、上位の語が縦)。
    #[save(2)]
    pub pos: u32,
    /// 入力の追加の語 (dwExtraInfo。入力でなければ 0)。
    #[save(3)]
    pub extra: u32,
}

impl Last {
    /// 時刻 `time` に位置 `pt` で積まれ、追加の語が `extra` のメッセージを取り出した後の値。
    ///
    /// # 契約
    /// - 後: 時刻と追加の語はそのまま、位置は下位の語が横で上位の語が縦 @kani(user_message_extra)
    #[must_use]
    pub const fn taken(time: TickCount, pt: Point<i32>, extra: u32) -> Last {
        Last { time: time.get(), pos: point_word(pt), extra }
    }

    /// 追加の語を `extra` に替える。
    ///
    /// # 契約
    /// - 後: 前の追加の語。時刻と位置は変えない @kani(user_message_extra)
    #[flux_rs::spec(fn(&mut Last, u32) -> u32)]
    pub const fn put_extra(&mut self, extra: u32) -> u32 {
        core::mem::replace(&mut self.extra, extra)
    }
}
