//! `InternetSetStatusCallback` の知らせ。ハンドルごとの手続きと、呼ぶ順に溜めた知らせ ([`Notice`])。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md の「状態の知らせ」)。子のハンドルは作ったときの親の手続きを写し、後で親に置いても
//! 子は変わらない。呼び出し側の値が 0 のハンドルは知らせを受けない (作った知らせは親の値を使う)。

use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Ptr;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{Handles, Hinternet, Node, Wire, case};
use crate::WininetCase;

/// INTERNET_INVALID_STATUS_CALLBACK。
const INVALID_CALLBACK: u32 = u32::MAX;

/// ハンドルに置いた手続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Status {
    /// 手続きの番地。
    pub target: u32,
    /// 置いた関数の文字種。知らせの文字もこの形で渡す。
    pub text: Encoding,
}

/// 知らせ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Event {
    /// 名前を引き始めた。
    Resolving(Vec<u8>),
    /// 名前が引けた (番地の文字)。
    Resolved(Vec<u8>),
    /// つなぎ始めた (番地の文字)。
    Connecting(Vec<u8>),
    /// つながった (番地の文字)。
    Connected(Vec<u8>),
    /// 送り始めた。
    Sending,
    /// 送り終えた (バイト数)。
    Sent(u32),
    /// 受け取り始めた。
    Receiving,
    /// 受け取った (バイト数、接続が閉じれば 0)。
    Received(u32),
    /// 接続を閉じ始めた。
    Closing,
    /// 接続を閉じた。
    Closed,
    /// ハンドルを作った (作ったハンドル)。
    Created(u32),
    /// ハンドルを閉じる (閉じるハンドル)。
    HandleClosing(u32),
    /// 代理を調べる。
    Detecting,
    /// Cookie を付けて送る (付けた数)。
    CookiesSent(u32),
    /// 返事の Cookie を覚えた (期限の無いものと期限のあるもの)。
    CookiesReceived {
        /// 期限の無い数。
        sessions: u32,
        /// 期限のある数。
        persistent: u32,
    },
    /// 行き先を移した (移り先の URL)。
    Redirect(Vec<u8>),
    /// 覚えた返事で答える。
    FromCache,
    /// 非同期の操作を終えた (INTERNET_ASYNC_RESULT の戻り値と誤り)。
    Completed {
        /// 関数の戻り値。
        result: u32,
        /// 失敗の誤りか、InternetQueryDataAvailable の読めるバイト数。
        error: u32,
    },
}

/// 手続きに渡す中身。
enum Info {
    None,
    Handle(u32),
    /// W の手続きには UTF-16 で渡す名前と URL。
    Name(Vec<u8>),
    /// どちらの手続きにも ANSI で渡す番地の文字。
    Text(Vec<u8>),
    Number(u32),
    Words(Vec<u32>),
    /// INTERNET_ASYNC_RESULT。戻り値は番地の幅。
    Completion { result: u32, error: u32 },
}

impl Event {
    /// INTERNET_STATUS の番号。
    const fn code(&self) -> u32 {
        match self {
            Self::Resolving(_) => 10,
            Self::Resolved(_) => 11,
            Self::Connecting(_) => 20,
            Self::Connected(_) => 21,
            Self::Sending => 30,
            Self::Sent(_) => 31,
            Self::Receiving => 40,
            Self::Received(_) => 41,
            Self::Closing => 50,
            Self::Closed => 51,
            Self::Created(_) => 60,
            Self::Completed { .. } => 100,
            Self::HandleClosing(_) => 70,
            Self::Detecting => 80,
            Self::Redirect(_) => 110,
            Self::CookiesSent(_) => 320,
            Self::CookiesReceived { .. } => 321,
            Self::FromCache => 327,
        }
    }

    fn info(&self) -> Info {
        match self {
            Self::Resolving(text) | Self::Redirect(text) => Info::Name(text.clone()),
            Self::Resolved(text) | Self::Connecting(text) | Self::Connected(text) => Info::Text(text.clone()),
            Self::Sent(count) | Self::Received(count) => Info::Number(*count),
            Self::Created(handle) | Self::HandleClosing(handle) => Info::Handle(*handle),
            Self::CookiesSent(count) => Info::Words(vec![*count, 0, 0]),
            Self::CookiesReceived { sessions, persistent } => Info::Words(vec![*sessions, *persistent, sessions.saturating_add(*persistent), 0, 0, 0, 0]),
            Self::FromCache => Info::Words(vec![1, 0, 0, 0]),
            Self::Completed { result, error } => Info::Completion { result: *result, error: *error },
            Self::Sending | Self::Receiving | Self::Closing | Self::Closed | Self::Detecting => Info::None,
        }
    }
}

/// 中身の長さ。知らせの中身は 4 GiB より短い。
fn counted(length: usize) -> u32 {
    sake_num::len32(length).absent(Absent::PastEnd, u32::MAX)
}

/// 呼ぶ手続きと、渡すもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Notice {
    callback: Status,
    handle: u32,
    context: u64,
    event: Event,
}

impl Notice {
    /// 何の知らせか。
    pub(crate) const fn event(&self) -> &Event {
        &self.event
    }

    /// 番地の幅が `word` のプログラムの手続きの呼び出し `(ハンドル, 呼び出し側の値, 番号, 中身, 長さ)`。引く名前と移り先の URL は
    /// UTF-16 の手続きには UTF-16 にして、長さは終わりの 0 を除く文字の数。他の文字は終わりの 0 を含むバイト数の ANSI。
    ///
    /// # 契約
    /// - 後: 中身の無い知らせは番地 0 と長さ 0、他は中身とその長さを渡す @test(a_notice_is_laid_out_for_the_program)
    #[must_use]
    pub fn call(&self, word: Word) -> Invoke {
        let (block, length) = match self.event.info() {
            Info::None => (None, 0),
            Info::Handle(handle) => {
                let bytes: Vec<u8> = handle.to_le_bytes().into_iter().chain(core::iter::repeat_n(0, sake_num::host_len(word.size().saturating_sub(4)))).collect();
                (Some(bytes), word.size())
            }
            Info::Number(number) => (Some(number.to_le_bytes().to_vec()), 4),
            Info::Words(words) => {
                let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
                let length = counted(bytes.len());
                (Some(bytes), length)
            }
            Info::Completion { result, error } => {
                // x64 の戻り値は 8 バイトで、誤りの後ろを 4 バイト詰める
                let result = result.to_le_bytes().into_iter().chain(core::iter::repeat_n(0, sake_num::host_len(word.size().saturating_sub(4))));
                let padding = core::iter::repeat_n(0, sake_num::host_len(word.size().saturating_sub(4)));
                let bytes: Vec<u8> = result.chain(error.to_le_bytes()).chain(padding).collect();
                let length = counted(bytes.len());
                (Some(bytes), length)
            }
            Info::Name(text) if self.callback.text == Encoding::Wide => {
                let mut units: Vec<u16> = String::from_utf8_lossy(&text).encode_utf16().collect();
                // 長さは終わりの 0 を数えない
                let length = counted(units.len());
                units.push(0);
                (Some(units.iter().flat_map(|unit| unit.to_le_bytes()).collect()), length)
            }
            Info::Name(mut text) | Info::Text(mut text) => {
                text.push(0);
                let length = counted(text.len());
                (Some(text), length)
            }
        };
        let args = vec![
            Argument::Value(self.handle),
            Argument::LongPtr(self.context),
            Argument::Value(self.event.code()),
            match block {
                Some(bytes) => Argument::Block(bytes),
                None => Argument::Value(0),
            },
            Argument::Value(length),
        ];
        Invoke { target: self.callback.target, args }
    }
}

impl Handles {
    /// ハンドル `handle` の知らせを溜める。手続きが無いか呼び出し側の値が 0 なら何もしない。
    ///
    /// # 契約
    /// - 後: 溜めた順に呼ぶ知らせになる @test(events_are_told_to_handles_with_a_context)
    pub fn tell(&mut self, handle: u32, event: Event) {
        let context = self.get(handle).map(|entry| entry.context);
        if let Some(context) = context {
            self.queue(handle, context, event);
        }
    }

    /// ハンドル `handle` のセッションが INTERNET_FLAG_ASYNC で開いたものか。
    #[must_use]
    pub(crate) fn asynchronous(&self, handle: u32) -> bool {
        let mut at = handle;
        while let Some(entry) = self.get(at) {
            if let Node::Internet { asynchronous, .. } = entry.node {
                return asynchronous;
            }
            at = entry.parent;
        }
        false
    }

    /// ハンドル `handle` の完了を知らせる相手と呼び出し側の値。`under_session` なら InternetOpen のハンドル。
    #[must_use]
    pub(crate) fn report_of(&self, handle: u32, under_session: bool) -> (u32, u64) {
        let context = self.get(handle).map(|entry| entry.context).absent(Absent::NotFound, 0);
        let mut at = handle;
        while under_session && let Some(entry) = self.get(at) && !matches!(entry.node, Node::Internet { .. }) {
            at = entry.parent;
        }
        (at, context)
    }

    /// 親のハンドル `parent` に、作ったハンドル `made` を知らせる。呼び出し側の値は作ったハンドルのもの、0 なら親のもの。
    pub(crate) fn created(&mut self, parent: u32, made: u32) {
        let own = self.get(made).map(|entry| entry.context);
        let Some(context) = own.filter(|&context| context != 0).or_else(|| self.get(parent).map(|entry| entry.context)) else { return };
        self.queue(parent, context, Event::Created(made));
    }

    /// 手続きは知らせを受けるハンドル (`made` を知らせるときは親) から取る。
    pub(crate) fn queue(&mut self, handle: u32, context: u64, event: Event) {
        let Some(&callback) = self.callbacks.get(&handle) else { return };
        if context != 0 {
            self.notices.push(Notice { callback, handle, context, event });
        }
    }

    /// 溜めた知らせを、呼ぶ順に取り出す。
    pub(crate) fn take_notices(&mut self) -> Vec<Notice> {
        core::mem::take(&mut self.notices)
    }

    /// ハンドル `handle` の手続きを `callback` にして (番地 0 は外す)、前の番地を返す。無いハンドルは `None`。
    ///
    /// # 契約
    /// - 後: これから作る子はこの手続きを写し、作り済みの子は変わらない @test(a_callback_is_copied_to_children_made_later)
    pub(crate) fn set_callback(&mut self, handle: u32, callback: Status) -> Option<u32> {
        self.get(handle)?;
        let before = if callback.target == 0 { self.callbacks.remove(&handle) } else { self.callbacks.insert(handle, callback) };
        Some(match before {
            Some(status) => status.target,
            None => 0,
        })
    }
}

/// `InternetSetStatusCallback(ハンドル, 手続き)`。
fn set(state: Wire<'_>, handle: Hinternet, callback: Ptr, text: Encoding) -> Result<Answer, Halt> {
    // 4 GiB より上の手続きを持つプログラムは無い
    let Some(target) = callback.near() else { return Err(case(WininetCase::HighCallback)) };
    Ok(match state.handles.set_callback(handle.0, Status { target: target.get(), text }) {
        Some(before) => Answer::fail(WinError::SUCCESS, before),
        None => Answer::fail(WinError::INVALID_HANDLE, INVALID_CALLBACK),
    })
}

/// `InternetSetStatusCallbackA`。
pub fn set_a(state: Wire<'_>, (handle, callback): (Hinternet, Ptr)) -> Result<Answer, Halt> {
    set(state, handle, callback, Encoding::Ansi)
}

/// `InternetSetStatusCallbackW`。
pub fn set_w(state: Wire<'_>, (handle, callback): (Hinternet, Ptr)) -> Result<Answer, Halt> {
    set(state, handle, callback, Encoding::Wide)
}
