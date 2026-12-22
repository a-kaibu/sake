//! スレッドのメッセージの列。

use std::collections::VecDeque;

use kome::{ObjectId, ThreadId};

use super::changes::{Changes, QS_ALLPOSTMESSAGE, QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, QS_POSTMESSAGE, QS_RAWINPUT};
use super::input::raw::Raw;
use super::input::{Kind, Queued, WM_KEYDOWN, WM_MOUSEMOVE};
use super::{Hwnd, Message, input, seq};

/// スレッドのメッセージの列。投函と入力と WM_QUIT は、入った種類の印 ([`Changes`]) を立てるこの型の口からだけ積む。
#[derive(Debug)]
pub struct Queue {
    /// 投函したメッセージ。
    posted: VecDeque<Message>,
    /// PostQuitMessage の終了コード。
    quit: Option<u32>,
    /// 最後に確かめた後で入った入力の種類 (MsgWaitForMultipleObjects が見る)。
    pub changes: Changes,
    /// MsgWaitForMultipleObjects の「全て」の待ちが、対象の揃わないまま残した列の合図 ([`super::msgwait`])。
    pub lit: bool,
    /// 列に何か入ったことを、待っている GetMessageA へ知らせる資源。
    pub wake: ObjectId,
    /// 入力のメッセージ (届いた順)。
    input: VecDeque<Queued>,
    /// 他から送られた、まだ手続きへ渡していない処理 (活性化の変化)。取り出すときに先に処理する。
    pub incoming: VecDeque<seq::Step>,
    /// 別のスレッドから送られたメッセージを手続きで処理している間の送り手 (入れ子の内側が後ろ。`InSendMessage` が見る)。
    pub replying: Replies<super::sent::Sender>,
    /// 同期のキーの状態。
    pub keys: input::keys::Keys,
    /// キーボードのフォーカス。
    pub focus: Option<Hwnd>,
    /// このスレッドのウィンドウが、フォーカスか WINNLSEnableIME で WM_IME_SETCONTEXT を受けたことがあるか ([`super::ime`])。
    pub ime_started: bool,
    /// 最後に取り出した VK_PACKET の文字 (TranslateMessageA が WM_CHAR にする)。
    pub packet: u16,
    /// 二度押しの判定に使う、最後に取り出したボタンを押したメッセージ。
    pub click: Option<input::Click>,
    /// 最後に取り出したメッセージの付け足しの値 (GetMessageExtraInfo)。
    pub extra: u32,
    /// 最後に取り除いたメッセージが WM_INPUT なら、そのハンドルと中身 (GetRawInputData)。
    pub raw: Option<(u32, Raw)>,
}

impl Queue {
    /// 空の列。
    ///
    /// # 契約
    /// - 後: 投函も入力も段もフォーカスも無い、`wake` で起こす列 @test(taking_follows_the_windows_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(ObjectId) -> Queue)]
    pub fn new(wake: ObjectId) -> Queue {
        Queue {
            posted: VecDeque::new(),
            quit: None,
            changes: Changes::new(),
            lit: false,
            wake,
            input: VecDeque::new(),
            incoming: VecDeque::new(),
            replying: Replies::new(),
            keys: input::keys::Keys::default(),
            focus: None,
            ime_started: false,
            packet: 0,
            click: None,
            extra: 0,
            raw: None,
        }
    }

    /// 投函したメッセージ (古い順)。
    ///
    /// # 契約
    /// - 後: 投函した順のメッセージ @test(taking_follows_the_windows_order)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Queue) -> &VecDeque<Message>)]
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
    #[flux_rs::spec(fn(&Queue) -> Option<u32>)]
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
    /// - 後: 印が無くなる @test(sake::guests quitqueue::the_default_host_matches_windows)
    /// - 変える: self.quit
    #[flux_rs::spec(fn(&mut Queue))]
    pub const fn clear_quit(&mut self) {
        self.quit = None;
    }

    /// 入力のメッセージ (届いた順)。
    ///
    /// # 契約
    /// - 後: 届いた順の入力 @test(the_input_scenario_matches_windows)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Queue) -> &VecDeque<Queued>)]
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
                last.message.lparam = input::keys::repeat(last.message.lparam);
            }
            Some(_) | None => self.input.push_back(entry),
        }
        self.changes.mark(bits(entry.kind));
    }

    /// 列にある投函と入力の種類 (QS_*)。
    ///
    /// # 契約
    /// - 後: 投函か WM_QUIT があれば QS_POSTMESSAGE・QS_ALLPOSTMESSAGE、入力は各々の種類の印の和 @test(sake::guests rawmsg::the_default_host_matches_windows) @test(sake::guests sendwait::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 印はどの値でも (重ねるだけ)
    #[flux_rs::spec(fn(&Queue) -> u32)]
    #[must_use]
    pub fn present(&self) -> u32 {
        let mut all = if self.posted.is_empty() && self.quit.is_none() { 0 } else { QS_POSTMESSAGE | QS_ALLPOSTMESSAGE };
        for queued in &self.input {
            all |= bits(queued.kind);
        }
        all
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
        let Some(focus) = self.focus else { return };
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
/// - 後: キーは QS_KEY、マウスの動きは QS_MOUSEMOVE、ボタンとホイールは QS_MOUSEBUTTON、生の入力は QS_RAWINPUT、TrackMouseEvent の WM_MOUSELEAVE は投函なので QS_POSTMESSAGE・QS_ALLPOSTMESSAGE @test(the_input_scenario_matches_windows) @test(sake::guests rawmsg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印は種類ごとに決まる値
#[flux_rs::spec(fn(Kind) -> u32)]
const fn bits(kind: Kind) -> u32 {
    match kind {
        Kind::Key { .. } => QS_KEY,
        Kind::Mouse { button: None, .. } => QS_MOUSEMOVE,
        Kind::Mouse { button: Some(_), .. } | Kind::Wheel { .. } => QS_MOUSEBUTTON,
        Kind::Leave => QS_POSTMESSAGE | QS_ALLPOSTMESSAGE,
        Kind::Raw(_) => QS_RAWINPUT,
    }
}

/// スレッドごとのメッセージの列 (スレッドの番号の順)。スレッドは少ないので、番号の順に並べた一つの切れ端に置く (二分探索で
/// 引く)。BTreeMap の葉 (11 個ぶんの場所) と違い、列の大きさ × 使う数に近い場所しか取らない。
#[derive(Debug, Default)]
pub struct Queues {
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
    #[flux_rs::spec(fn() -> Queues)]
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
    #[flux_rs::spec(fn(&Queues, ThreadId) -> Result<usize, usize>)]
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
    #[flux_rs::spec(fn(&Queues, &ThreadId) -> Option<&Queue>)]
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
    #[flux_rs::spec(fn(&Queues) -> bool)]
    #[must_use]
    pub fn ime_started(&self) -> bool {
        self.slots.iter().any(|(_, queue)| queue.ime_started)
    }

    /// `thread` の列があるか。
    ///
    /// # 契約
    /// - 後: `thread` の列があれば真 @test(sake::messages messages::queues_follow_a_sorted_map)
    ///
    /// 篩型で絞らない: スレッドはどれでも
    #[flux_rs::spec(fn(&Queues, &ThreadId) -> bool)]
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
    #[flux_rs::spec(fn(&Queues) -> &[(ThreadId, Queue)])]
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
            if queue.focus == Some(hwnd) {
                queue.focus = None;
            }
            if queue.click.is_some_and(|click| click.hwnd == hwnd) {
                queue.click = None;
            }
        }
    }
}

/// 別のスレッドから送られたメッセージを手続きで処理している間の送り手の積み重ね (入れ子の内側が後ろ)。送り手を
/// 積む・降ろすのはこの型だけで、降ろすときに一番内側の送り手と合わなければ断る。
#[derive(Debug)]
pub struct Replies<T> {
    senders: Vec<T>,
}

impl<T: Copy + PartialEq> Replies<T> {
    /// 空の積み重ね。
    ///
    /// # 契約
    /// - 後: 送り手が無い @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn() -> Replies<T>)]
    pub const fn new() -> Replies<T> {
        Replies { senders: Vec::new() }
    }

    /// 送り手 `sender` のメッセージを手続きへ渡し始める。
    ///
    /// # 契約
    /// - 後: `sender` が一番内側になる @kani(user_replies_nest)
    /// - 変える: self.senders
    ///
    /// 篩型で絞らない: 送り手はどれでも
    #[flux_rs::spec(fn(&mut Replies<T>, T))]
    pub fn begin(&mut self, sender: T) {
        self.senders.push(sender);
    }

    /// 送り手 `sender` のメッセージの手続きが返った。
    ///
    /// # 契約
    /// - 拒む: 一番内側の送り手が `sender` でなければ `false` で何も変えない @kani(user_replies_nest)
    /// - 後: 一番内側の `sender` を降ろして `true` @kani(user_replies_nest)
    /// - 変える: self.senders
    ///
    /// 篩型で絞らない: 送り手はどれでも
    #[flux_rs::spec(fn(&mut Replies<T>, T) -> bool)]
    pub fn end(&mut self, sender: T) -> bool {
        if self.senders.last() != Some(&sender) {
            return false;
        }
        self.senders.pop();
        true
    }

    /// 送られたメッセージを処理している最中か (`InSendMessage`)。
    ///
    /// # 契約
    /// - 後: 降ろしていない送り手があれば真 @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Replies<T>) -> bool)]
    pub const fn active(&self) -> bool {
        !self.senders.is_empty()
    }

    /// 降ろしていない送り手 (外側から)。
    ///
    /// # 契約
    /// - 後: 積んだ順の送り手 @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Replies<T>) -> &[T])]
    pub fn senders(&self) -> &[T] {
        &self.senders
    }

    /// 一番内側の送り手 (`InSendMessageEx`)。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 降ろしていない送り手があれば一番内側のもの、無ければ `None` @kani(user_replies_nest)
    ///
    /// 篩型で絞らない: 整数を返さない
    #[flux_rs::spec(fn(&Replies<T>) -> Option<T>)]
    pub fn innermost(&self) -> Option<T> {
        self.senders.last().copied()
    }
}
