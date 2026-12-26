//! スレッドの列に、最後に確かめた後で入った入力の種類 (QS_* の印)。MsgWaitForMultipleObjects は、この印が待つ種類と重なるときに
//! WAIT_OBJECT_0 + nCount を返し、GetQueueStatus は下位の語で答えて降ろし、GetInputState はキーとボタンの印を見て降ろす。
//!
//! Windows 実機 (guest/msgwait.golden・queuestat.golden・inputstate.golden・inputscan.golden) で測った規則:
//! - 印は投函や入力が列に入ると立ち、取り出し (PeekMessageA・GetMessageA。取り除かなくても、何も取り出さなくても) が、番号の範囲の
//!   及ぶ種類 ([`covered`]) を降ろす。宛先のウィンドウの選び方は関わらない (look.*)。待つ関数は降ろさない。
//! - マウスの動きは、装置から届いた後の初めの取り出しで列へ移り、そのときまた印が立つ。だから二度目の取り出しで降りる (raw・asked)。
//! - タイマは期限が来たときに印が立つ。取り出すか覗くまでは、次の周期が来ても立ち直さない (unread)。

use sake_save::Save;
use kome::Instant;


/// QS_KEY: キーの入力。
pub const QS_KEY: u32 = 0x0001;
/// QS_MOUSEMOVE: マウスの動き。
pub const QS_MOUSEMOVE: u32 = 0x0002;
/// QS_MOUSEBUTTON: マウスのボタンとホイール。
pub const QS_MOUSEBUTTON: u32 = 0x0004;
/// QS_POSTMESSAGE: 投函したメッセージ。
pub const QS_POSTMESSAGE: u32 = 0x0008;
/// QS_TIMER: WM_TIMER。
pub const QS_TIMER: u32 = 0x0010;
/// QS_PAINT: WM_PAINT。
pub const QS_PAINT: u32 = 0x0020;
/// QS_SENDMESSAGE: 他のスレッドから送られたメッセージ。
pub const QS_SENDMESSAGE: u32 = 0x0040;
/// QS_ALLPOSTMESSAGE: 投函したメッセージ (番号の範囲の無い取り出しだけが降ろす)。
pub const QS_ALLPOSTMESSAGE: u32 = 0x0100;
/// QS_RAWINPUT: 登録した機器の生の入力 (WM_INPUT)。
pub const QS_RAWINPUT: u32 = 0x0400;
/// QS_ALLINPUT: 全ての入力。
pub const QS_ALLINPUT: u32 = 0x04FF;

/// キーのメッセージの番号 (WM_KEYFIRST から WM_UNICHAR まで)。
const KEYS: (u32, u32) = (0x0100, 0x0109);
/// クライアントの外のボタンのメッセージの番号。
const FRAME_BUTTONS: (u32, u32) = (0x00A1, 0x00A9);
/// クライアントのボタンとホイールのメッセージの番号。
const BUTTONS: (u32, u32) = (0x0201, 0x020E);
/// WM_NCMOUSEMOVE。
const WM_NCMOUSEMOVE: u32 = 0x00A0;
/// WM_MOUSEMOVE。
const WM_MOUSEMOVE: u32 = 0x0200;
/// WM_TIMER。
const WM_TIMER: u32 = 0x0113;
/// WM_SYSTIMER。
const WM_SYSTIMER: u32 = 0x0118;
/// WM_PAINT。
const WM_PAINT: u32 = 0x000F;
/// WM_QUEUESYNC だけの範囲は、キーとマウスの印も降ろす。
const WM_QUEUESYNC: u32 = 0x0023;

/// 取り出すメッセージの番号の範囲 (GetMessageA・PeekMessageA の first・last)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageRange {
    /// 下限。
    pub first: u32,
    /// 上限 (0 は上限なし。下限より小さければ外側)。
    pub last: u32,
}

impl From<(u32, u32)> for MessageRange {
    fn from((first, last): (u32, u32)) -> Self {
        Self { first, last }
    }
}

impl MessageRange {
    /// 範囲が `message` を選ぶか。
    ///
    /// # 契約
    /// - 後: 上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @test(a_range_holds_what_windows_takes) @test(sake::messages exhaustive_message_ranges)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub const fn holds(self, message: u32) -> bool {
        let Self { first, last } = self;
        if last == 0 {
            first <= message
        } else if first > last {
            message < last || first < message
        } else {
            first <= message && message <= last
        }
    }
}

/// 番号の範囲 `given` が、番号の並び `kind` のメッセージに及ぶか。
///
/// # 契約
/// - 後: 上限が 0 か下限以上なら、二つの範囲が重なるとき。逆順なら、下限が並びの初めより後で、上限が並びの終わりより前のとき @kani(user_changes_covered)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn reaches((first, last): (u32, u32), (start, end): (u32, u32)) -> bool {
    if last == 0 {
        first <= end
    } else if first > last {
        start < first && last < end
    } else {
        first <= end && start <= last
    }
}

/// `found` なら印 `bit`、違えば 0。
///
/// # 契約
/// - 後: `found` なら `bit`、違えば 0 @kani(user_changes_covered)
///
/// 篩型で絞らない: 印はどの値でも (選ぶだけ)
const fn when(found: bool, bit: u32) -> u32 {
    if found { bit } else { 0 }
}

/// 番号の範囲 `range` (`None` は範囲なし) の取り出しが降ろす印。
///
/// # 契約
/// - 後: QS_POSTMESSAGE と QS_SENDMESSAGE はいつも。QS_ALLPOSTMESSAGE は範囲が無いか全ての番号のとき。他は範囲がその種類の番号に及ぶとき (キーとボタンは並びで、マウスの動き・タイマ・描き直しは番号の一つずつで比べる) @kani(user_changes_covered) @test(sake::guests inputscan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
pub const fn covered(range: Option<MessageRange>) -> u32 {
    let Some(given) = range else { return u32::MAX };
    let sync = given.first == WM_QUEUESYNC && given.last == WM_QUEUESYNC;
    let pair = (given.first, given.last);
    QS_POSTMESSAGE
        | QS_SENDMESSAGE
        | when(given.first == 0 && given.last == u32::MAX, QS_ALLPOSTMESSAGE)
        | when(sync || reaches(pair, KEYS), QS_KEY)
        | when(sync || reaches(pair, FRAME_BUTTONS) || reaches(pair, BUTTONS), QS_MOUSEBUTTON)
        | when(sync || given.holds(WM_NCMOUSEMOVE) || given.holds(WM_MOUSEMOVE), QS_MOUSEMOVE)
        | when(given.holds(WM_TIMER) || given.holds(WM_SYSTIMER), QS_TIMER)
        | when(given.holds(WM_PAINT), QS_PAINT)
}

/// 最後に確かめた後で入った入力の種類。描き直しの印はウィンドウの更新の領域 (`sake-user32` の更新の領域) が、タイマの印は期限が持つ。
#[derive(Clone, Copy, Debug, Default, Save)]
pub struct Changes {
    #[save(1)]
    bits: u32,
    /// マウスの動きが、装置から届いてまだ取り出しの見る列へ移っていないか。
    #[save(2)]
    arriving: bool,
    /// タイマの印を最後に降ろした時刻 (まだなら `None`)。
    #[save(3)]
    timers: Option<Instant>,
}

impl Changes {
    /// 種類 `bits` (QS_*) の入力が入った。
    ///
    /// # 契約
    /// - 後: `bits` の印が立つ (他の印はそのまま)。マウスの動きなら、次に及ぶ取り出しでまた立つ @kani(user_changes_follow_the_peeks)
    /// - 変える: self.bits, self.arriving
    ///
    /// 篩型で絞らない: 印はどの値でも (重ねるだけ)
    #[flux_rs::spec(fn(&mut Changes, u32))]
    pub const fn mark(&mut self, bits: u32) {
        self.bits |= bits;
        self.arriving |= bits & QS_MOUSEMOVE != 0;
    }

    /// 番号の範囲 `range` の取り出しが、時刻 `now` に列を確かめた。
    ///
    /// # 契約
    /// - 後: [`covered`] の印を降ろす。装置から届いたマウスの動きに及べば、列へ移して印を立てる @kani(user_changes_follow_the_peeks) @test(sake::guests inputscan::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号と時刻はどの値でも (比べて覚えるだけ)
    #[flux_rs::spec(fn(&mut Changes, Option<MessageRange>, Instant))]
    pub const fn checked(&mut self, range: Option<MessageRange>, now: Instant) {
        let covered = covered(range);
        self.asked(covered, now);
        if self.arriving && covered & QS_MOUSEMOVE != 0 {
            self.arriving = false;
            self.bits |= QS_MOUSEMOVE;
        }
    }

    /// 種類 `mask` の印を時刻 `now` に尋ねて降ろす (GetQueueStatus・GetInputState)。
    ///
    /// # 契約
    /// - 後: `mask` の印が降りる。他の印はそのまま。タイマの印は `now` までのものが降りる @kani(user_changes_follow_the_peeks)
    /// - 変える: self.bits, self.timers
    ///
    /// 篩型で絞らない: 印と時刻はどの値でも
    #[flux_rs::spec(fn(&mut Changes, u32, Instant))]
    pub const fn asked(&mut self, mask: u32, now: Instant) {
        self.bits &= !mask;
        if mask & QS_TIMER != 0 {
            self.timers = Some(now);
        }
    }

    /// 印のうち `mask` と重なるもの (描き直しとタイマは含まない)。
    ///
    /// # 契約
    /// - 後: 立っている印と `mask` の共通の部分 @kani(user_changes_follow_the_peeks)
    ///
    /// 篩型で絞らない: 印はどの値でも
    #[must_use]
    pub const fn pending(&self, mask: u32) -> u32 {
        self.bits & mask
    }

    /// 時刻 `fired` に出せるようになったタイマの印が、まだ立っているか。
    ///
    /// # 契約
    /// - 後: タイマの印を降ろしていないか、最後に降ろしたのが `fired` より前なら真 @kani(user_timer_is_new_after_the_check)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
    #[must_use]
    pub fn timer(&self, fired: Instant) -> bool {
        self.timers.is_none_or(|asked| fired > asked)
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
