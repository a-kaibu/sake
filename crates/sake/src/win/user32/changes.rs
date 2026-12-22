//! スレッドの列に、最後に確かめた後で入った入力の種類 (QS_* の印)。MsgWaitForMultipleObjects は、この印が待つ種類と
//! 重なるときに WAIT_OBJECT_0 + nCount を返す。
//!
//! Windows 実機 (guest/msgwait.golden) で測った規則:
//! - 印は投函や入力が列に入ると立ち、選び方の無い (hwnd が NULL で番号の範囲が無い) PeekMessageA で消える。取り除かない
//!   PeekMessageA でも消える (post.peeked)。MsgWaitForMultipleObjects は消さない (post.again)。
//! - タイマは期限が来たときに印が立つ (timer.fire)。最後に確かめた時刻より後の期限を新しいものとする。
//! - 選び方のある PeekMessageA・GetMessageA が消す印は測っていない。その後 ([`Seen::Partly`]) は、その後に入ったものは
//!   新しいと分かるが、前から列に残るものが新しいかは分からないので、それがあれば待ちを断る。

use kome::Instant;

use super::Filter;
use super::Target;
use super::retrieve::How;

/// QS_KEY: キーの入力。
pub(crate) const QS_KEY: u32 = 0x0001;
/// QS_MOUSEMOVE: マウスの動き。
pub(crate) const QS_MOUSEMOVE: u32 = 0x0002;
/// QS_MOUSEBUTTON: マウスのボタンとホイール。
pub(crate) const QS_MOUSEBUTTON: u32 = 0x0004;
/// QS_POSTMESSAGE: 投函したメッセージ。
pub(crate) const QS_POSTMESSAGE: u32 = 0x0008;
/// QS_TIMER: WM_TIMER。
pub(crate) const QS_TIMER: u32 = 0x0010;
/// QS_PAINT: WM_PAINT。
pub(crate) const QS_PAINT: u32 = 0x0020;
/// QS_SENDMESSAGE: 別のスレッドから送られたメッセージ。
pub(crate) const QS_SENDMESSAGE: u32 = 0x0040;
/// QS_ALLPOSTMESSAGE: 投函したメッセージ (選び方に関わらない)。
pub(crate) const QS_ALLPOSTMESSAGE: u32 = 0x0100;
/// QS_RAWINPUT: 登録した機器の生の入力 (WM_INPUT)。
pub(crate) const QS_RAWINPUT: u32 = 0x0400;
/// QS_ALLINPUT: 全ての入力。
pub(crate) const QS_ALLINPUT: u32 = 0x04FF;

/// 最後に列を確かめた時。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// まだ確かめていない (列を作った後の全てが新しい)。
    Never,
    /// 選び方の無い PeekMessageA で確かめた時刻。
    At(Instant),
    /// 印を消す規則を測っていない取り出し (選び方のある PeekMessageA か GetMessageA) をした時刻。
    Partly(Instant),
}

/// 最後に確かめた後で入った入力の種類。
#[derive(Clone, Copy, Debug)]
pub struct Changes {
    bits: u32,
    seen: Seen,
}

impl Changes {
    /// 何も入っていない、まだ確かめていない印。
    ///
    /// # 契約
    /// - 後: 印が無く、まだ確かめていない @kani(user_changes_follow_the_peeks)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn() -> Changes)]
    pub const fn new() -> Changes {
        Changes { bits: 0, seen: Seen::Never }
    }

    /// 種類 `bits` (QS_*) の入力が入った。
    ///
    /// # 契約
    /// - 後: `bits` の印が立つ (他の印はそのまま) @kani(user_changes_follow_the_peeks)
    /// - 変える: self.bits
    ///
    /// 篩型で絞らない: 印はどの値でも (重ねるだけ)
    #[flux_rs::spec(fn(&mut Changes, u32))]
    pub const fn mark(&mut self, bits: u32) {
        self.bits |= bits;
    }

    /// 取り出し `how` が選び方 `filter` で、時刻 `now` に列を確かめた。
    ///
    /// # 契約
    /// - 後: 印を消す。選び方の無い PeekMessageA なら `now` に確かめたとし、他は `now` に確かめ方を測っていない取り出しをしたとする (その前に入ったものは [`Seen::Partly`] で断る) @kani(user_changes_follow_the_peeks) @test(sake::guests msgwait::the_default_host_matches_windows)
    /// - 変える: self.bits, self.seen
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Changes, How, Filter, Instant))]
    pub const fn checked(&mut self, how: How, filter: Filter, now: Instant) {
        match (how, filter.target, filter.range) {
            (How::Peek { .. }, Target::Any, None) => {
                self.bits = 0;
                self.seen = Seen::At(now);
            }
            (How::Get, _, _) | (How::Peek { .. }, Target::Thread | Target::Window(_), _) | (How::Peek { .. }, Target::Any, Some(_)) => {
                self.bits = 0;
                self.seen = Seen::Partly(now);
            }
        }
    }

    /// 印のうち `mask` と重なるもの。
    ///
    /// # 契約
    /// - 後: 立っている印と `mask` の共通の部分 @kani(user_changes_follow_the_peeks)
    ///
    /// 篩型で絞らない: 印はどの値でも
    #[flux_rs::spec(fn(&Changes, u32) -> u32)]
    pub const fn pending(&self, mask: u32) -> u32 {
        self.bits & mask
    }

    /// 印のうち `mask` と重なるものを消して返す (GetQueueStatus)。
    ///
    /// # 契約
    /// - 後: 立っていた印と `mask` の共通の部分を返し、その印だけが消える @kani(user_changes_follow_the_peeks) @test(sake::guests rawmsg::the_default_host_matches_windows) @test(sake::guests sendwait::the_default_host_matches_windows)
    /// - 変える: self.bits
    ///
    /// 篩型で絞らない: 印はどの値でも
    #[flux_rs::spec(fn(&mut Changes, u32) -> u32)]
    pub const fn take(&mut self, mask: u32) -> u32 {
        let found = self.bits & mask;
        self.bits &= !mask;
        found
    }

    /// 最後に確かめた時。
    ///
    /// # 契約
    /// - 後: 最後に [`Changes::checked`] で覚えた時 (まだなら `Never`) @kani(user_changes_follow_the_peeks)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Changes) -> Seen)]
    pub const fn seen(&self) -> Seen {
        self.seen
    }
}

/// 期限 `due` のタイマが、最後に確かめた時 `seen` の後に出せるようになったか (まだ確かめていなければどれも)。
///
/// # 契約
/// - 拒む: 確かめ方を測っていない取り出しの時刻 `at` に対し `due <= at` なら、新しいか分からないので `None` @kani(user_timer_is_new_after_the_check)
/// - 後: `Never` なら真、`At(at)` なら `due > at`、`Partly(at)` で `due > at` なら真 @kani(user_timer_is_new_after_the_check)
///
/// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Seen, Instant) -> Option<bool>)]
pub(crate) fn newer(seen: Seen, due: Instant) -> Option<bool> {
    match seen {
        Seen::Never => Some(true),
        Seen::At(at) => Some(due > at),
        Seen::Partly(at) => (due > at).then_some(true),
    }
}
