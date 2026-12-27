//! スレッドのメッセージの列。
//!
//! 送られた処理の型 `S` と、キーボードのフォーカスの型 `F` は、列を使う側が決める。

mod entry;
mod replies;
mod table;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use kome::{Instant, ObjectId};
use sake_geom::Point;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::changes::{Changes, MessageRange, QS_ALLPOSTMESSAGE, QS_POSTMESSAGE, QS_SENDMESSAGE, QS_TIMER};
use crate::hung::Read;
use crate::input::{Click, Queued};
use crate::keys::Keys;
use entry::input_bits;
use crate::mapping::point_word;
use crate::message::{Msg, TickCount};

pub use replies::{Replies, Sender, SenderKind};
pub use table::Queues;

/// 列のスレッドのキーボードのフォーカス。移し方は、列を使う側が決める。
pub trait KeyboardFocus: Copy + Default + core::fmt::Debug {
    /// フォーカスのあるウィンドウ。
    fn hwnd(self) -> Option<Hwnd>;
    /// 段を送らずにフォーカスを外す。
    fn leave(&mut self);
}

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

/// スレッドのメッセージの列。投函と入力と他から送られた処理と WM_QUIT は、入った種類の印 ([`Changes`]) を立てるこの型の口からだけ積む。
#[derive(Debug, Save)]
pub struct Queue<S, F> {
    /// 投函したメッセージ。
    #[save(1)]
    posted: VecDeque<Msg>,
    /// PostQuitMessage の終了コード。
    #[save(2)]
    quit: Option<u32>,
    /// WM_QUIT を取り除いた後で、まだ次の取り出しをしていないか (それまで投函の印が残る。Windows 実機 guest/queuestat.golden の quit.taken)。
    #[save(3)]
    quitting: bool,
    /// 最後に確かめた後で入った入力の種類 (MsgWaitForMultipleObjects・GetQueueStatus が見る)。
    #[save(4)]
    changes: Changes,
    /// 最後に渡したメッセージの時刻と位置と追加の語 (GetMessageTime・GetMessagePos・GetMessageExtraInfo)。
    #[save(5)]
    pub last: Last,
    /// 列を最後に読んだ時 (IsHungAppWindow が見る)。
    #[save(6)]
    pub read: Read,
    /// MsgWaitForMultipleObjects の「全て」の待ちが、対象の揃わないまま残した列の合図 ([`super::msgwait`])。
    #[save(7)]
    pub lit: bool,
    /// 列に何か入ったことを、待っている GetMessageA へ知らせる資源。
    #[save(8)]
    pub wake: ObjectId,
    /// 入力のメッセージ (届いた順)。
    #[save(9)]
    input: VecDeque<Queued>,
    /// 他から送られた、まだ手続きへ渡していない処理 (活性化の変化)。取り出すときに先に処理する。
    #[save(10)]
    incoming: VecDeque<S>,
    /// 別のスレッドから送られたメッセージを手続きで処理している間の送り手 (入れ子の内側が後ろ。`InSendMessage` が見る)。
    #[save(11)]
    pub replying: Replies<Sender>,
    /// 同期のキーの状態。
    #[save(12)]
    pub keys: Keys,
    /// キーボードのフォーカス。
    #[save(13)]
    pub focus: F,
    /// このスレッドのウィンドウが、フォーカスか WINNLSEnableIME で WM_IME_SETCONTEXT を受けたことがあるか ([`super::ime`])。
    #[save(14)]
    pub ime_started: bool,
    /// 最後に取り出した VK_PACKET の文字 (TranslateMessageA が WM_CHAR にする)。
    #[save(15)]
    pub packet: u16,
    /// 二度押しの判定に使う、最後に取り出したボタンを押したメッセージ。
    #[save(16)]
    pub click: Option<Click>,
    /// ShowWindowAsync の頼みを積んでから、まだ取り出しが列を見ていない (GetQueueStatus の QS_SENDMESSAGE はその間だけ立つ。
    /// Windows 実機 guest/showasync.golden の own.taken)。頼みの列は [`crate::User`] の表に持つ。
    #[save(17, absent = false)]
    shows_unseen: bool,
}

impl<S, F: KeyboardFocus> Queue<S, F> {
    /// 時刻 `now` に作る空の列。
    ///
    /// # 契約
    /// - 後: 投函も入力も段もフォーカスも無い、`wake` で起こす列 @test(taking_follows_the_windows_order)
    #[must_use]
    pub fn new(wake: ObjectId, now: Instant) -> Queue<S, F> {
        Queue {
            posted: VecDeque::new(),
            quit: None,
            quitting: false,
            changes: Changes::default(),
            last: Last::default(),
            read: Read::at(now),
            lit: false,
            wake,
            input: VecDeque::new(),
            incoming: VecDeque::new(),
            replying: Replies::new(),
            keys: Keys::default(),
            focus: F::default(),
            ime_started: false,
            packet: 0,
            click: None,
            shows_unseen: false,
        }
    }

    /// 投函したメッセージ (古い順)。
    ///
    /// # 契約
    /// - 後: 投函した順のメッセージ @test(taking_follows_the_windows_order)
    #[must_use]
    pub const fn posted(&self) -> &VecDeque<Msg> {
        &self.posted
    }

    /// メッセージ `message` を投函する。
    ///
    /// # 契約
    /// - 後: 投函の最後に積み、投函の印 (QS_POSTMESSAGE・QS_ALLPOSTMESSAGE) を立てる @test(sake::guests msgwait::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S, F>, Msg))]
    pub fn post(&mut self, message: Msg) {
        self.posted.push_back(message);
        self.changes.mark(QS_POSTMESSAGE | QS_ALLPOSTMESSAGE);
    }

    /// `at` 番目の投函を取り出す。
    ///
    /// # 契約
    /// - 拒む: `at` 番目が無ければ `None` で何も変えない @test(taking_follows_the_windows_order)
    /// - 後: `at` 番目の投函を外して返す @test(taking_follows_the_windows_order)
    #[flux_rs::spec(fn(&mut Queue<S, F>, usize) -> Option<Msg>)]
    pub fn remove_posted(&mut self, at: usize) -> Option<Msg> {
        self.posted.remove(at)
    }

    /// PostQuitMessage の終了コード。
    ///
    /// # 契約
    /// - 拒む: WM_QUIT の印が無ければ `None`
    /// - 後: 立てた WM_QUIT の印の終了コード @test(sake::guests quitqueue::the_default_host_matches_windows)
    #[must_use]
    pub const fn quit(&self) -> Option<u32> {
        self.quit
    }

    /// WM_QUIT の印を終了コード `code` で立てる。
    ///
    /// # 契約
    /// - 後: WM_QUIT の印を立て、投函の印 (QS_POSTMESSAGE・QS_ALLPOSTMESSAGE) を立てる @test(sake::guests quitqueue::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S, F>, u32))]
    pub const fn post_quit(&mut self, code: u32) {
        self.quit = Some(code);
        self.changes.mark(QS_POSTMESSAGE | QS_ALLPOSTMESSAGE);
    }

    /// WM_QUIT の印を降ろす。
    ///
    /// # 契約
    /// - 後: 印が無くなる。投函の印は次の取り出しまで残る @test(sake::guests quitqueue::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S, F>))]
    pub const fn clear_quit(&mut self) {
        self.quit = None;
        self.quitting = true;
    }

    /// 番号の範囲 `range` の取り出しが、時刻 `now` に列を見る。
    ///
    /// # 契約
    /// - 後: 範囲の及ぶ種類の新しい印が降り、取り除いた WM_QUIT の印も降りる @test(sake::guests queuestat::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S, F>, Option<(u32, u32)>, Instant))]
    pub fn looked(&mut self, range: Option<(u32, u32)>, now: Instant) {
        self.quitting = false;
        self.shows_unseen = false;
        self.changes.checked(range.map(MessageRange::from), now);
    }

    /// 新しい入力の印。
    ///
    /// # 契約
    /// - 後: 立っている印 @test(sake::guests queuestat::the_default_host_matches_windows)
    #[must_use]
    pub const fn changes(&self) -> &Changes {
        &self.changes
    }

    /// 種類 `mask` の新しい印を時刻 `now` に尋ねて降ろす。
    ///
    /// # 契約
    /// - 後: `mask` の印が降りる ([`Changes::asked`]) @test(sake::guests queuestat::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S, F>, u32, Instant))]
    pub const fn asked(&mut self, mask: u32, now: Instant) {
        self.changes.asked(mask, now);
    }

    /// 出せるようになったタイマを外した: タイマの新しい印は残る (Windows 実機 guest/msgwaitex.golden の timer.killed)。
    ///
    /// # 契約
    /// - 後: QS_TIMER の印が立つ。列にあるものは変えない @test(sake::guests msgwaitex::the_default_host_matches_windows)
    pub const fn timer_left(&mut self) {
        self.changes.mark(QS_TIMER);
    }

    /// 他から送られた、まだ手続きへ渡していない処理 (古い順)。
    ///
    /// # 契約
    /// - 後: 積んだ順の処理 @test(sake::guests notify::the_default_host_matches_windows)
    #[must_use]
    pub const fn incoming(&self) -> &VecDeque<S> {
        &self.incoming
    }

    /// 他から送られた処理 `steps` を積む。
    ///
    /// # 契約
    /// - 後: 処理の最後に積み、送られたメッセージの印 (QS_SENDMESSAGE) を立てる (`steps` が空なら何もしない) @test(sake::guests queuestat::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S, F>, Vec<S>))]
    pub fn receive(&mut self, steps: Vec<S>) {
        if !steps.is_empty() {
            self.changes.mark(QS_SENDMESSAGE);
        }
        self.incoming.extend(steps);
    }

    /// 他から送られた最も古い処理を取り出す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 最も古い処理を外して返す @test(sake::guests notify::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S, F>) -> Option<S>)]
    pub fn next_incoming(&mut self) -> Option<S> {
        self.incoming.pop_front()
    }

    /// 後で行う見せる・隠すを積んだ印を立てる。
    ///
    /// # 契約
    /// - 後: 次の取り出しまで QS_SENDMESSAGE の印を立てる @test(sake::guests showasync::the_default_host_matches_windows)
    pub const fn show_asked(&mut self) {
        self.changes.mark(QS_SENDMESSAGE);
        self.shows_unseen = true;
    }

    /// 列に今ある投函・WM_QUIT・入力・送られた処理の種類 (GetQueueStatus の上位の語のうち、列の持つもの)。
    ///
    /// # 契約
    /// - 後: 投函か WM_QUIT か (取り除いてから次の取り出しまでの WM_QUIT か) WM_MOUSELEAVE があれば QS_POSTMESSAGE・QS_ALLPOSTMESSAGE、キー・動き・ボタンの入力があればその印、送られた処理があれば QS_SENDMESSAGE @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests inputstate::the_default_host_matches_windows)
    #[must_use]
    pub fn waiting(&self) -> u32 {
        let mut bits = 0;
        if !self.posted.is_empty() || self.quit.is_some() || self.quitting {
            bits |= QS_POSTMESSAGE | QS_ALLPOSTMESSAGE;
        }
        if !self.incoming.is_empty() || self.shows_unseen {
            bits |= QS_SENDMESSAGE;
        }
        for entry in &self.input {
            bits |= input_bits(entry.kind);
        }
        bits
    }
}
