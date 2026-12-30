//! SysTreeView32 のウィンドウの手続き (guest/treeview.golden)。外へ頼むことは [`Call`] で、知らせの順は [`super::flow`] が持つ。

use core::num::TryFromIntError;

use sake_ordered::BTreeMap;
use sake_num::low_word;
use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::flow::{Flow, Unmeasured};
use super::metrics::Client;
use super::Tree;
use crate::cases::Comctl32Case;

mod items;
mod keys;
mod messages;
mod notify;
mod paint;

pub use paint::{Canvas, Painting};

/// 窓ごとの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Control {
    /// 項目の木。
    pub tree: Tree,
    /// 項目の名前を描く書体。
    pub font: u32,
    /// 親。
    parent: Hwnd,
    /// 打って探している文字列。
    search: Vec<u8>,
    /// 打って探す字を最後に受けた時刻。
    typed: u32,
    /// 見た目が変わりうるメッセージを扱って、まだ描き直しを頼んでいない。
    stale: bool,
}

/// 窓ごとの木の一覧。
#[derive(Debug, Default, Save)]
pub struct Trees(BTreeMap<Hwnd, Control>);

impl Trees {
    /// # 契約
    /// - 拒む: 状態の無いウィンドウは `None`
    /// - 後: その状態 @test(sake::guests treeview::the_default_host_matches_windows)
    pub fn get_mut(&mut self, hwnd: Hwnd) -> Option<&mut Control> {
        self.0.get_mut(&hwnd)
    }
}

/// 窓と今の入力の様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// 親。
    pub parent: Option<Hwnd>,
    /// 子の番号。
    pub id: u32,
    /// ウィンドウの様式。
    pub style: u32,
    /// クライアントの大きさ (縦のスクロールバーを除く)。
    pub client: (i32, i32),
    /// 鍵盤の焦点を持つか。
    pub focused: bool,
    /// Shift と Ctrl を押しているか。
    pub modifiers: (bool, bool),
    /// 今取り出したメッセージの時刻。
    pub time: u32,
}

/// メッセージを渡す関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forward {
    /// SendMessageA。
    Send,
    /// DefWindowProcA。
    Default,
}

/// 外への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// 窓の様子を問う。
    Facts(Hwnd),
    /// 既定の書体を作る。
    Font,
    /// 書体 `font` で名前の幅を測る。
    Measure {
        /// 書体。
        font: u32,
        /// 名前のバイト。
        text: Vec<u8>,
    },
    /// 親へ WM_NOTIFY を送る。入れ物は貸して読み戻す。
    Tell {
        /// 親。
        parent: Hwnd,
        /// 子の番号 (wParam)。
        id: u32,
        /// 知らせの構造体。
        block: Vec<u8>,
    },
    /// 窓の手続きか既定の手続きを呼ぶ。
    Send {
        /// 呼ぶ関数。
        to: Forward,
        /// 宛先。
        hwnd: Hwnd,
        /// 番号。
        message: u32,
        /// wParam。
        wparam: u32,
        /// lParam。
        lparam: u32,
    },
    /// 縦のスクロールバーの様式を付けるか外す。
    Scrollbar {
        /// 窓。
        hwnd: Hwnd,
        /// 付けるか。
        shown: bool,
    },
    /// 書体を消す。
    Delete(u32),
    /// 書体の tmHeight を問う。
    Tall(u32),
    /// BeginPaint。
    BeginPaint(Hwnd),
    /// EndPaint。
    EndPaint {
        /// 窓。
        hwnd: Hwnd,
        /// BeginPaint の返した PAINTSTRUCT。
        block: Vec<u8>,
    },
    /// 木を描く。
    Draw(Box<Canvas>),
    /// InvalidateRect (窓の全体、地は消さない)。
    Invalidate(Hwnd),
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replied {
    /// 窓の様子 (無い窓は `None`)。
    Facts(Option<Facts>),
    /// 値。
    Value(u32),
    /// 知らせの戻り値と、読み戻した入れ物。
    Told {
        /// 戻り値。
        result: u32,
        /// 入れ物。
        block: Vec<u8>,
    },
}

impl Ask for Call {
    type Reply = Replied;
}

/// 受けたメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Message {
    /// 窓。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: u32,
    /// wParam。
    pub wparam: u32,
    /// lParam。
    pub lparam: u32,
    /// 呼んだプログラムが 64 ビットか。
    pub wide: bool,
}

/// 手順を進めた後の答え方。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 手順の答え。
    Flow,
    /// 決まった値。
    Value(u32),
}

/// 進みかけの手順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Running {
    /// 窓。
    pub hwnd: Hwnd,
    /// 手順。
    pub flow: Flow,
    /// 終わった後の答え。
    pub after: After,
}

/// 続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 窓の様子が届いたら、メッセージを扱う。
    Start(Message),
    /// 書体を作ったら、親に知らせの形を問う。
    Fonted(Hwnd),
    /// 知らせの形が届いたら、WM_CREATE を終える。
    Formatted,
    /// 名前の幅が届いたら、項目を足す。
    Measured(Message, Box<items::Pending>),
    /// 知らせが戻ったら、窓の様子を問い直す。
    Told(Box<Running>),
    /// 様子が届いたら、知らせの答えで手順を進める。
    Resumed(Box<Running>, u32),
    /// TVN_KEYDOWN が戻ったら、キーの動きをする。
    Pressed(Message),
    /// TVN_GETDISPINFO が戻ったら、TVITEM を書く。
    Displayed(Message, Box<items::Wanted>),
    /// 頼んだことが終わったら、窓 (状態があれば) の答えをする。
    Answer(Hwnd, u32),
    /// 頼んだ関数の戻り値を答える。
    Returned,
    /// BeginPaint が戻ったら、地の色を問う。
    Began(Box<Painting>),
    /// 地のブラシが届いた。
    Coloured(Box<Painting>),
    /// NM_CUSTOMDRAW が戻った。
    Customised(Box<Painting>, u32),
    /// 書体の高さが届いたら描く。
    Lettered(Box<Painting>, u32),
    /// 描き終えた。
    Drawn(Box<Painting>),
}

/// 手続きの借りるもの。
pub struct View<'a> {
    /// 木の一覧。
    pub trees: &'a mut Trees,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 手続きの一手。
pub(super) type Stepped = Result<Step<Call, Next>, Halt>;

/// 値を答える。
pub(super) const fn done(value: u32) -> Stepped {
    Ok(Step::Done(Answer::new(value)))
}

/// 測っていない使い方を止める。
pub(super) fn refused<T>(case: Comctl32Case) -> Result<T, Halt> {
    Err(Halt::Refused(case.into()))
}

/// 手順の組み立ての失敗を止まる訳にする。
pub(super) fn measured<T>(result: Result<T, Unmeasured>) -> Result<T, Halt> {
    match result {
        Ok(value) => Ok(value),
        Err(Unmeasured::NoItem) => refused(Comctl32Case::TreeMissing),
        Err(Unmeasured::Key) => refused(Comctl32Case::TreeKey),
    }
}

/// 窓の状態。
pub(super) fn held(trees: &mut Trees, hwnd: Hwnd) -> Result<&mut Control, Halt> {
    match trees.get_mut(hwnd) {
        Some(control) => Ok(control),
        None => refused(Comctl32Case::TreeWindow),
    }
}

/// クライアントの大きさ。
pub(super) const fn client(facts: Facts) -> Client {
    Client { width: facts.client.0, height: facts.client.1 }
}

/// `SysTreeView32` の手続き。
pub struct TreeProc;

impl Operation for TreeProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);
    type State<'a> = View<'a>;
    type Ask = Call;
    type Next = Next;

    /// # 契約
    /// - 後: 窓の様子を問うてから、メッセージごとの動き @test(sake::guests treeview::the_default_host_matches_windows)
    fn start(_: View<'_>, (hwnd, message, wparam, lparam): Self::Args) -> Stepped {
        let wide = lparam.width == Word::Wide;
        let message = Message { hwnd, message: message.0, wparam: low_word(wparam.0), lparam: low_word(lparam.value), wide };
        Ok(Step::Ask(Call::Facts(hwnd), Next::Start(message)))
    }

    /// # 契約
    /// - 後: 続きの通り @test(sake::guests treeview::the_default_host_matches_windows)
    fn resume(state: View<'_>, next: Next, reply: Replied) -> Stepped {
        let View { trees, mut guest } = state;
        let settled = match &next {
            Next::Answer(hwnd, _) => Some(*hwnd),
            Next::Start(message) | Next::Measured(message, _) | Next::Pressed(message) | Next::Displayed(message, _) => Some(message.hwnd),
            Next::Resumed(running, _) => Some(running.hwnd),
            Next::Fonted(_) | Next::Formatted | Next::Told(_) | Next::Returned | Next::Began(_) | Next::Coloured(_) | Next::Customised(..) | Next::Lettered(..) | Next::Drawn(_) => None,
        };
        let step = go(View { trees: &mut *trees, guest: guest.reborrow() }, next, reply)?;
        // 手順を終える前に、見た目が変わりうるなら描き直しを頼む。
        if let (Step::Done(answer), Some(hwnd)) = (&step, settled)
            && let Some(control) = trees.get_mut(hwnd)
            && core::mem::take(&mut control.stale)
        {
            return Ok(Step::Ask(Call::Invalidate(hwnd), Next::Answer(hwnd, answer.value)));
        }
        Ok(step)
    }
}

/// 続き `next` を答え `reply` で進める。
fn go(state: View<'_>, next: Next, reply: Replied) -> Stepped {
        match (next, reply) {
            (Next::Start(message), Replied::Facts(Some(facts))) => messages::handle(state, message, facts),
            (Next::Fonted(hwnd), Replied::Value(font)) => messages::fonted(state, hwnd, font),
            (Next::Formatted, Replied::Value(format)) => messages::formatted(format),
            (Next::Measured(message, pending), Replied::Value(width)) => items::insert::insert(state, message, *pending, width),
            (Next::Told(running), Replied::Told { result, .. }) => Ok(Step::Ask(Call::Facts(running.hwnd), Next::Resumed(running, result))),
            (Next::Resumed(running, result), Replied::Facts(Some(facts))) => notify::advance(state, *running, facts, result),
            (Next::Pressed(message), Replied::Told { .. }) => Ok(Step::Ask(Call::Facts(message.hwnd), Next::Pressed(message))),
            (Next::Pressed(message), Replied::Facts(Some(facts))) => keys::pressed(state, message, facts),
            (Next::Displayed(message, wanted), Replied::Told { block, .. }) => items::read::displayed(state, message, *wanted, &block),
            (Next::Answer(_, value), _) | (Next::Returned, Replied::Value(value)) => done(value),
            (Next::Start(_) | Next::Resumed(..) | Next::Pressed(_), Replied::Facts(None)) => refused(Comctl32Case::TreeWindow),
            (Next::Began(painting), Replied::Told { result, block }) => paint::began(state, *painting, result, block),
            (Next::Coloured(painting), Replied::Value(brush)) => paint::coloured(state, *painting, brush),
            (Next::Customised(painting, brush), Replied::Told { result, .. }) => paint::customised(state, *painting, brush, result),
            (Next::Lettered(painting, brush), Replied::Value(tall)) => paint::lettered(state, *painting, brush, tall.cast_signed()),
            (Next::Drawn(painting), _) => paint::drawn(*painting),
            _ => refused(Comctl32Case::TreeMessage),
        }
}

/// 数を答えの語にする。
pub(super) fn count(value: usize) -> u32 {
    match u32::try_from(value) {
        Ok(value) => value,
        Err(TryFromIntError { .. }) => u32::MAX,
    }
}

/// ゲストの番地。
pub(super) const fn va(address: u32) -> Va {
    Va::new(address)
}
