//! スレッドのメッセージの列。

use sake_save::Save;
use std::collections::VecDeque;

use kome::{Instant, ObjectId, ThreadId};

use sake_user32_core::changes::{Changes, MessageRange, QS_ALLPOSTMESSAGE, QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, QS_POSTMESSAGE, QS_RAWINPUT, QS_SENDMESSAGE, QS_TIMER};
use super::input::{Kind, Queued, WM_KEYDOWN, WM_MOUSEMOVE};
use super::message::TickCount;
use super::{Hwnd, Message, Point, input, seq};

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
    ///
    /// 篩型で絞らない: 位置と語はどの値でも (詰めるだけ)
    pub fn taken(time: TickCount, pt: Point, extra: u32) -> Last {
        Last { time: time.get(), pos: input::point_lparam(pt), extra }
    }

    /// 追加の語を `extra` に替える。
    ///
    /// # 契約
    /// - 後: 前の追加の語。時刻と位置は変えない @kani(user_message_extra)
    /// - 変える: self.extra
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Last, u32) -> u32)]
    pub const fn put_extra(&mut self, extra: u32) -> u32 {
        core::mem::replace(&mut self.extra, extra)
    }
}

/// スレッドのメッセージの列。投函と入力と他から送られた処理と WM_QUIT は、入った種類の印 ([`Changes`]) を立てるこの型の口からだけ積む。
#[derive(Debug, Save)]
pub struct Queue {
    /// 投函したメッセージ。
    #[save(1)]
    posted: VecDeque<Message>,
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
    pub read: super::hung::Read,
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
    incoming: VecDeque<seq::Step>,
    /// 別のスレッドから送られたメッセージを手続きで処理している間の送り手 (入れ子の内側が後ろ。`InSendMessage` が見る)。
    #[save(11)]
    pub replying: Replies<super::sent::Sender>,
    /// 同期のキーの状態。
    #[save(12)]
    pub keys: sake_user32_core::keys::Keys,
    /// キーボードのフォーカス。
    #[save(13)]
    pub focus: seq::Focus,
    /// このスレッドのウィンドウが、フォーカスか WINNLSEnableIME で WM_IME_SETCONTEXT を受けたことがあるか ([`super::ime`])。
    #[save(14)]
    pub ime_started: bool,
    /// 最後に取り出した VK_PACKET の文字 (TranslateMessageA が WM_CHAR にする)。
    #[save(15)]
    pub packet: u16,
    /// 二度押しの判定に使う、最後に取り出したボタンを押したメッセージ。
    #[save(16)]
    pub click: Option<input::Click>,
    /// ShowWindowAsync の頼みを積んでから、まだ取り出しが列を見ていない (GetQueueStatus の QS_SENDMESSAGE はその間だけ立つ。
    /// Windows 実機 guest/showasync.golden の own.taken)。頼みの列は [`crate::User`] の表に持つ。
    #[save(17, absent = false)]
    shows_unseen: bool,
}

// スレッドの列はまとめて確保される (空きの分も)。一部のスレッドだけが持つものは User の表に置く。
const _: () = assert!(size_of::<Queue>() <= 488);

impl Queue {
    /// 時刻 `now` に作る空の列。
    ///
    /// # 契約
    /// - 後: 投函も入力も段もフォーカスも無い、`wake` で起こす列 @test(taking_follows_the_windows_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    pub fn new(wake: ObjectId, now: Instant) -> Queue {
        Queue {
            posted: VecDeque::new(),
            quit: None,
            quitting: false,
            changes: Changes::default(),
            last: Last::default(),
            read: super::hung::Read::at(now),
            lit: false,
            wake,
            input: VecDeque::new(),
            incoming: VecDeque::new(),
            replying: Replies::new(),
            keys: sake_user32_core::keys::Keys::default(),
            focus: seq::Focus::default(),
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
    ///
    /// 篩型で絞らない: 整数を返さない
    #[must_use]
    pub const fn posted(&self) -> &VecDeque<Message> {
        &self.posted
    }

    /// メッセージ `message` を投函する。
    ///
    /// # 契約
    /// - 後: 投函の最後に積み、投函の印 (QS_POSTMESSAGE・QS_ALLPOSTMESSAGE) を立てる @test(sake::guests msgwait::the_default_host_matches_windows)
    /// - 変える: self.posted, self.changes
    ///
    /// 篩型で絞らない: メッセージはどの値でも (積むだけ)
    #[flux_rs::spec(fn(&mut Queue, Message))]
    pub fn post(&mut self, message: Message) {
        self.posted.push_back(message);
        self.changes.mark(QS_POSTMESSAGE | QS_ALLPOSTMESSAGE);
    }

    /// `at` 番目の投函を取り出す。
    ///
    /// # 契約
    /// - 拒む: `at` 番目が無ければ `None` で何も変えない @test(taking_follows_the_windows_order)
    /// - 後: `at` 番目の投函を外して返す @test(taking_follows_the_windows_order)
    /// - 変える: self.posted
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲の外は `None`)
    #[flux_rs::spec(fn(&mut Queue, usize) -> Option<Message>)]
    pub fn remove_posted(&mut self, at: usize) -> Option<Message> {
        self.posted.remove(at)
    }

    /// PostQuitMessage の終了コード。
    ///
    /// # 契約
    /// - 拒む: WM_QUIT の印が無ければ `None`
    /// - 後: 立てた WM_QUIT の印の終了コード @test(sake::guests quitqueue::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 終了コードはどの値でも
    #[must_use]
    pub const fn quit(&self) -> Option<u32> {
        self.quit
    }

    /// WM_QUIT の印を終了コード `code` で立てる。
    ///
    /// # 契約
    /// - 後: WM_QUIT の印を立て、投函の印 (QS_POSTMESSAGE・QS_ALLPOSTMESSAGE) を立てる @test(sake::guests quitqueue::the_default_host_matches_windows)
    /// - 変える: self.quit, self.changes
    ///
    /// 篩型で絞らない: 終了コードはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Queue, u32))]
    pub const fn post_quit(&mut self, code: u32) {
        self.quit = Some(code);
        self.changes.mark(QS_POSTMESSAGE | QS_ALLPOSTMESSAGE);
    }

    /// WM_QUIT の印を降ろす。
    ///
    /// # 契約
    /// - 後: 印が無くなる。投函の印は次の取り出しまで残る @test(sake::guests quitqueue::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
    /// - 変える: self.quit, self.quitting
    #[flux_rs::spec(fn(&mut Queue))]
    pub const fn clear_quit(&mut self) {
        self.quit = None;
        self.quitting = true;
    }

    /// 番号の範囲 `range` の取り出しが、時刻 `now` に列を見る。
    ///
    /// # 契約
    /// - 後: 範囲の及ぶ種類の新しい印が降り、取り除いた WM_QUIT の印も降りる @test(sake::guests queuestat::the_default_host_matches_windows)
    /// - 変える: self.changes, self.quitting
    ///
    /// 篩型で絞らない: 番号と時刻はどの値でも (比べて覚えるだけ)
    #[flux_rs::spec(fn(&mut Queue, Option<(u32, u32)>, Instant))]
    pub fn looked(&mut self, range: Option<(u32, u32)>, now: Instant) {
        self.quitting = false;
        self.shows_unseen = false;
        self.changes.checked(range.map(MessageRange::from), now);
    }

    /// 新しい入力の印。
    ///
    /// # 契約
    /// - 後: 立っている印 @test(sake::guests queuestat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[must_use]
    pub const fn changes(&self) -> &Changes {
        &self.changes
    }

    /// 種類 `mask` の新しい印を時刻 `now` に尋ねて降ろす。
    ///
    /// # 契約
    /// - 後: `mask` の印が降りる ([`Changes::asked`]) @test(sake::guests queuestat::the_default_host_matches_windows)
    /// - 変える: self.changes
    ///
    /// 篩型で絞らない: 印と時刻はどの値でも
    #[flux_rs::spec(fn(&mut Queue, u32, Instant))]
    pub const fn asked(&mut self, mask: u32, now: Instant) {
        self.changes.asked(mask, now);
    }

    /// 出せるようになったタイマを外した: タイマの新しい印は残る (Windows 実機 guest/msgwaitex.golden の timer.killed)。
    ///
    /// # 契約
    /// - 後: QS_TIMER の印が立つ。列にあるものは変えない @test(sake::guests msgwaitex::the_default_host_matches_windows)
    /// - 変える: self.changes
    pub const fn timer_left(&mut self) {
        self.changes.mark(QS_TIMER);
    }

    /// 他から送られた、まだ手続きへ渡していない処理 (古い順)。
    ///
    /// # 契約
    /// - 後: 積んだ順の処理 @test(sake::guests notify::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[must_use]
    pub const fn incoming(&self) -> &VecDeque<seq::Step> {
        &self.incoming
    }

    /// 他から送られた処理 `steps` を積む。
    ///
    /// # 契約
    /// - 後: 処理の最後に積み、送られたメッセージの印 (QS_SENDMESSAGE) を立てる (`steps` が空なら何もしない) @test(sake::guests queuestat::the_default_host_matches_windows)
    /// - 変える: self.incoming, self.changes
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Queue, Vec<seq::Step>))]
    pub fn receive(&mut self, steps: Vec<seq::Step>) {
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
    /// - 変える: self.incoming
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&mut Queue) -> Option<seq::Step>)]
    pub fn next_incoming(&mut self) -> Option<seq::Step> {
        self.incoming.pop_front()
    }

    /// 後で行う見せる・隠すを積んだ印を立てる。
    ///
    /// # 契約
    /// - 後: 次の取り出しまで QS_SENDMESSAGE の印を立てる @test(sake::guests showasync::the_default_host_matches_windows)
    /// - 変える: self.shows_unseen, self.changes
    pub const fn show_asked(&mut self) {
        self.changes.mark(QS_SENDMESSAGE);
        self.shows_unseen = true;
    }

    /// 列に今ある投函・WM_QUIT・入力・送られた処理の種類 (GetQueueStatus の上位の語のうち、列の持つもの)。
    ///
    /// # 契約
    /// - 後: 投函か WM_QUIT か (取り除いてから次の取り出しまでの WM_QUIT か) WM_MOUSELEAVE があれば QS_POSTMESSAGE・QS_ALLPOSTMESSAGE、キー・動き・ボタンの入力があればその印、送られた処理があれば QS_SENDMESSAGE @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests inputstate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数は印の重なり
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

    /// 入力のメッセージ (届いた順)。
    ///
    /// # 契約
    /// - 後: 届いた順の入力 @test(the_input_scenario_matches_windows)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[must_use]
    pub const fn input(&self) -> &VecDeque<Queued> {
        &self.input
    }

    /// 入力 `entry` を積む。同じウィンドウへの続く WM_MOUSEMOVE は (間に WM_INPUT があっても) 最後の一つにし、同じキーの続く自動の繰り返しは前の入力の
    /// 繰り返しの数を足す。
    ///
    /// # 契約
    /// - 後: 入力を積むか前の入力へ重ね、入力の種類の印 ([`bits`]) を立てる @test(the_input_scenario_matches_windows)
    /// - 変える: self.input, self.changes
    ///
    /// 篩型で絞らない: 入力はどの値でも (積むだけ)
    #[flux_rs::spec(fn(&mut Queue, Queued))]
    pub fn push_input(&mut self, entry: Queued) {
        let message = entry.message;
        if message.message == WM_MOUSEMOVE
            && let Some(last) = self.input.iter().rposition(|queued| !matches!(queued.kind, Kind::Raw(_)))
            && self.input.get(last).is_some_and(|queued| queued.message.message == WM_MOUSEMOVE && queued.message.hwnd == message.hwnd)
        {
            self.input.remove(last);
        }
        match self.input.back_mut() {
            Some(last)
                if message.message == WM_KEYDOWN
                    && last.message.message == WM_KEYDOWN
                    && last.message.hwnd == message.hwnd
                    && last.message.wparam == message.wparam
                    && message.lparam & (1 << 30) != 0
                    && last.kind == entry.kind =>
            {
                last.message.lparam = sake_user32_core::keys::repeat(last.message.lparam);
            }
            Some(_) | None => self.input.push_back(entry),
        }
        self.changes.mark(input_bits(entry.kind));
    }

    /// 列にあるキーの宛先を、今のフォーカスにする (フォーカスが無ければ替えない)。
    ///
    /// Windows 実機 (guest/ctlinput.golden の key.tab): Tab の WM_KEYDOWN でフォーカスが移ると、もう届いていた WM_KEYUP は移った先が受ける。
    ///
    /// # 契約
    /// - 後: フォーカスがあれば、全てのキーの入力の宛先がそのウィンドウ @test(sake::guests ctlinput::the_default_host_matches_windows)
    /// - 変える: self.input
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Queue))]
    pub(super) fn aim_keys(&mut self) {
        let Some(focus) = self.focus.hwnd() else { return };
        for queued in &mut self.input {
            if let Kind::Key { .. } = queued.kind {
                queued.message.hwnd = focus.0;
            }
        }
    }

    /// まだ取り出していないボタンの入力の宛先を、マウスを捕まえたウィンドウ `capture` (クライアントの長方形 `client`) にする。
    ///
    /// Windows 実機 (guest/dlgspy.golden の check.first): 続けて押して放すと、押したのを受けて捕まえたボタンが、もう届いていた
    /// 放したメッセージを、当たりを確かめずに受ける。
    ///
    /// # 契約
    /// - 後: ボタンの入力の全てが、捕まえたウィンドウ宛ての、捕まえた印のあるもの @test(sake::guests dlgspy::the_default_host_matches_windows)
    /// - 変える: self.input
    pub(super) fn aim_buttons(&mut self, capture: Hwnd, client: super::Rect) {
        for queued in &mut self.input {
            if let Kind::Mouse { button: Some(_), captured } = &mut queued.kind
                && !*captured
            {
                *captured = true;
                queued.message.hwnd = capture.0;
                queued.message.lparam = input::point_lparam(client.to_client(queued.message.pt));
            }
        }
    }

    /// 通し番号 `serial` の入力を外す。
    ///
    /// # 契約
    /// - 後: その番号の入力が無くなる @test(the_input_scenario_matches_windows)
    /// - 変える: self.input
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Queue, u64))]
    pub fn remove_input(&mut self, serial: u64) {
        self.input.retain(|queued| queued.serial != serial);
    }

    /// ウィンドウ `hwnd` 宛ての投函と入力を捨てる。
    ///
    /// # 契約
    /// - 後: `hwnd` 宛ての投函と入力が無くなる @test(the_gui_scenario_matches_windows)
    /// - 変える: self.input, self.posted
    ///
    /// 篩型で絞らない: hwnd はどの値でも
    #[flux_rs::spec(fn(&mut Queue, u32))]
    pub fn forget_window(&mut self, hwnd: u32) {
        self.posted.retain(|message| message.hwnd != hwnd);
        self.input.retain(|queued| queued.message.hwnd != hwnd);
    }
}

/// 入力の種類 `kind` の印 (QS_*)。
///
/// # 契約
/// - 後: キーは QS_KEY、マウスの動きは QS_MOUSEMOVE、ボタンとホイールは QS_MOUSEBUTTON、生の入力は QS_RAWINPUT、TrackMouseEvent の WM_MOUSELEAVE は投函なので QS_POSTMESSAGE・QS_ALLPOSTMESSAGE @test(sake::guests inputstate::the_default_host_matches_windows) @test(sake::guests rawmsg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印は種類ごとに決まる値
const fn input_bits(kind: Kind) -> u32 {
    match kind {
        Kind::Key { .. } => QS_KEY,
        Kind::Mouse { button: None, .. } => QS_MOUSEMOVE,
        Kind::Mouse { button: Some(_), .. } | Kind::Wheel { .. } => QS_MOUSEBUTTON,
        Kind::Leave => QS_POSTMESSAGE | QS_ALLPOSTMESSAGE,
        Kind::Raw(_) => QS_RAWINPUT,
    }
}

/// スレッドごとのメッセージの列 (スレッドの番号の順)。スレッドは少ないので、番号の順に並べた一つの切れ端に置く (二分探索で
/// 引く)。BTreeMap の葉 (11 個ぶんの場所) や倍ずつ伸びる Vec (初めに 4 個ぶん) と違い、列の大きさ × 使う数に近い場所しか取らない。
#[derive(Debug, Default, Save)]
pub struct Queues {
    #[save(1)]
    slots: Vec<(ThreadId, Queue)>,
}

impl Queues {
    /// 列の無い表。
    ///
    /// # 契約
    /// - 後: どのスレッドの列も無い @test(sake::messages messages::queues_follow_a_sorted_map)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    pub const fn new() -> Queues {
        Queues { slots: Vec::new() }
    }

    /// `thread` の場所 (`Ok` はある位置、`Err` は入れる位置)。
    ///
    /// # 契約
    /// - 拒む: `thread` が無ければ `Err` (入れれば番号の順を保つ位置)
    /// - 後: 番号の順に並んだ切れ端の二分探索の答え @test(sake::messages messages::queues_follow_a_sorted_map)
    ///
    /// 篩型で絞らない: スレッドはどれでも
    fn find(&self, thread: ThreadId) -> Result<usize, usize> {
        self.slots.binary_search_by_key(&thread, |(id, _)| *id)
    }

    /// `thread` の列。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: `thread` の列 @test(sake::messages messages::queues_follow_a_sorted_map)
    ///
    /// 篩型で絞らない: スレッドはどれでも
    #[must_use]
    pub fn get(&self, thread: &ThreadId) -> Option<&Queue> {
        self.find(*thread).ok().and_then(|at| self.slots.get(at)).map(|(_, queue)| queue)
    }

    /// `thread` の列を書き換えのために貸す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: `thread` の列 @test(sake::messages messages::queues_follow_a_sorted_map)
    /// - 変える: self.slots
    ///
    /// 篩型で絞らない: スレッドはどれでも
    #[flux_rs::spec(fn(&mut Queues, &ThreadId) -> Option<&mut Queue>)]
    pub fn get_mut(&mut self, thread: &ThreadId) -> Option<&mut Queue> {
        let at = self.find(*thread).ok()?;
        self.slots.get_mut(at).map(|(_, queue)| queue)
    }

    /// 入力文脈のメッセージを受けたことのあるスレッドが一つでもあるか ([`Queue::ime_started`])。
    ///
    /// # 契約
    /// - 後: 印のある列があれば真 @test(sake::guests winnls_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    pub fn ime_started(&self) -> bool {
        self.slots.iter().any(|(_, queue)| queue.ime_started)
    }

    /// 列のあるスレッドに `other` の真のものがあるか。
    ///
    /// # 契約
    /// - 後: `other` の真のスレッドの列があれば真 @test(sake::messages messages::queues_follow_a_sorted_map)
    ///
    /// 篩型で絞らない: スレッドはどれでも
    #[must_use]
    pub(crate) fn any_thread(&self, other: impl Fn(ThreadId) -> bool) -> bool {
        self.slots.iter().any(|(thread, _)| other(*thread))
    }

    /// `thread` の列があるか。
    ///
    /// # 契約
    /// - 後: `thread` の列があれば真 @test(sake::messages messages::queues_follow_a_sorted_map)
    ///
    /// 篩型で絞らない: スレッドはどれでも
    #[must_use]
    pub fn contains(&self, thread: &ThreadId) -> bool {
        self.find(*thread).is_ok()
    }

    /// `thread` の列を `queue` にする。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: `thread` の列が `queue` (番号の順は保つ)。前の列があればそれを返す @test(sake::messages messages::queues_follow_a_sorted_map)
    /// - 変える: self.slots
    ///
    /// 篩型で絞らない: スレッドはどれでも
    #[flux_rs::spec(fn(&mut Queues, ThreadId, Queue) -> Option<Queue>)]
    pub fn insert(&mut self, thread: ThreadId, queue: Queue) -> Option<Queue> {
        match self.find(thread) {
            Ok(at) => self.slots.get_mut(at).map(|(_, old)| core::mem::replace(old, queue)),
            Err(at) => {
                // 窓を持つスレッドは多くが一つか二つ。初めに二つぶん、その後は一つずつ伸ばす。
                self.slots.reserve_exact(if self.slots.is_empty() { 2 } else { 1 });
                self.slots.insert(at, (thread, queue));
                None
            }
        }
    }

    /// `thread` の列を外す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None` で何も変えない
    /// - 後: `thread` の列を外して返す (他の順は保つ) @test(sake::messages messages::queues_follow_a_sorted_map)
    /// - 変える: self.slots
    ///
    /// 篩型で絞らない: スレッドはどれでも
    #[flux_rs::spec(fn(&mut Queues, &ThreadId) -> Option<Queue>)]
    pub fn remove(&mut self, thread: &ThreadId) -> Option<Queue> {
        let at = self.find(*thread).ok()?;
        Some(self.slots.remove(at).1)
    }

    /// スレッドと列の組 (スレッドの番号の順)。
    ///
    /// # 契約
    /// - 後: 番号の順の組 @test(sake::messages messages::queues_follow_a_sorted_map)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[must_use]
    pub fn slots(&self) -> &[(ThreadId, Queue)] {
        &self.slots
    }

    /// 壊したウィンドウ `hwnd` を全ての列から忘れる。
    ///
    /// # 契約
    /// - 後: どの列にも `hwnd` 宛ての投函と入力が無く、`hwnd` のフォーカスと二度押しの判定のボタンを外す @test(sake::guests createvis::the_default_host_matches_windows)
    /// - 変える: self.slots
    ///
    /// 篩型で絞らない: ウィンドウはどれでも
    #[flux_rs::spec(fn(&mut Queues, Hwnd))]
    pub fn forget_window(&mut self, hwnd: Hwnd) {
        for (_, queue) in &mut self.slots {
            queue.forget_window(hwnd.0);
            if queue.focus.hwnd() == Some(hwnd) {
                queue.focus.take();
            }
            if queue.click.is_some_and(|click| click.hwnd == hwnd) {
                queue.click = None;
            }
        }
    }
}

/// 別のスレッドから送られたメッセージを手続きで処理している間の送り手の積み重ね (入れ子の内側が後ろ)。送り手を
/// 積む・降ろす・先に答えるのはこの型だけで、降ろすときに一番内側の送り手と合わなければ断る。
#[derive(Debug, Save)]
pub struct Replies<T> {
    /// 送り手と、手続きが返る前に答えたか (ReplyMessage)。
    #[save(1)]
    senders: Vec<(T, bool)>,
}

impl<T: Copy + PartialEq> Replies<T> {
    /// 空の積み重ね。
    ///
    /// # 契約
    /// - 後: 送り手が無い @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    pub const fn new() -> Replies<T> {
        Replies { senders: Vec::new() }
    }

    /// 送り手 `sender` のメッセージを手続きへ渡し始める。
    ///
    /// # 契約
    /// - 後: まだ答えていない `sender` が一番内側になる @kani(user_replies_nest)
    /// - 変える: self.senders
    ///
    /// 篩型で絞らない: 送り手はどれでも
    #[flux_rs::spec(fn(&mut Replies<T>, T))]
    pub fn begin(&mut self, sender: T) {
        self.senders.push((sender, false));
    }

    /// 一番内側の送り手へ、手続きが返る前に答える (ReplyMessage)。
    ///
    /// # 契約
    /// - 拒む: 送り手が無いか、もう答えていれば `None` で何も変えない @kani(user_replies_nest)
    /// - 後: 一番内側の送り手を答えたとし、その送り手を返す @kani(user_replies_nest)
    /// - 変える: self.senders
    ///
    /// 篩型で絞らない: 送り手はどれでも
    #[flux_rs::spec(fn(&mut Replies<T>) -> Option<T>)]
    pub fn reply(&mut self) -> Option<T> {
        match self.senders.last_mut() {
            Some((sender, replied)) if !*replied => {
                *replied = true;
                Some(*sender)
            }
            Some(_) | None => None,
        }
    }

    /// 送り手 `sender` のメッセージの手続きが返った。
    ///
    /// # 契約
    /// - 拒む: 一番内側の送り手が `sender` でなければ `None` で何も変えない @kani(user_replies_nest)
    /// - 後: 一番内側の `sender` を降ろし、先に答えていたかを返す @kani(user_replies_nest)
    /// - 変える: self.senders
    ///
    /// 篩型で絞らない: 送り手はどれでも
    #[flux_rs::spec(fn(&mut Replies<T>, T) -> Option<bool>)]
    pub fn end(&mut self, sender: T) -> Option<bool> {
        let (_, replied) = self.senders.last().copied().filter(|(last, _)| *last == sender)?;
        self.senders.pop();
        Some(replied)
    }

    /// 送られたメッセージを処理している最中か (`InSendMessage`)。
    ///
    /// # 契約
    /// - 後: 降ろしていない送り手があれば (先に答えていても) 真 @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    pub const fn active(&self) -> bool {
        !self.senders.is_empty()
    }

    /// 降ろしていない送り手と、先に答えたか (外側から)。
    ///
    /// # 契約
    /// - 後: 積んだ順の送り手 @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    pub fn senders(&self) -> &[(T, bool)] {
        &self.senders
    }

    /// 一番内側の送り手と、先に答えたか (`InSendMessageEx`)。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 降ろしていない送り手があれば一番内側のもの、無ければ `None` @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    pub fn innermost(&self) -> Option<(T, bool)> {
        self.senders.last().copied()
    }
}
