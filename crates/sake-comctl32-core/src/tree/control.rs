//! SysTreeView32 のウィンドウの手続き (guest/treeview.golden)。外へ頼むことは [`Call`] で、知らせの順は [`super::flow`] が持つ。

use core::num::TryFromIntError;

use sake_ordered::BTreeMap;
use sake_num::low_word;
use sake_save::Save;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::flow::Unmeasured;
use super::metrics::Client;
use super::scroll::Wheel;
use super::Tree;
use crate::cases::Comctl32Case;

mod items;
mod keys;
mod messages;
mod mouse;
mod notify;
mod paint;
mod press;
mod scroll;
mod steps;

pub use press::Press;
pub use paint::{Canvas, Name, Painting};
pub use steps::{Forward, Call, Replied, Message, After, Running, Next};

/// 窓ごとの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Control {
    /// 項目の木。
    pub tree: Tree,
    /// 項目の名前を描く書体。
    pub font: u32,
    /// 木が自分で作った書体。WM_SETFONT の 0 で戻り、窓と共に消す。
    made: u32,
    /// 親。
    parent: Hwnd,
    /// 打って探している文字列。
    search: Vec<u8>,
    /// 打って探す字を最後に受けた時刻。
    typed: u32,
    /// 打って探さずに捨てる、この後の WM_CHAR の数。
    ignored: u32,
    /// 見た目が変わりうるメッセージを扱って、まだ描き直しを頼んでいない。
    stale: bool,
}

/// 窓ごとの木の一覧。
#[derive(Debug, Default, Save)]
pub struct Trees {
    controls: BTreeMap<Hwnd, Control>,
    /// まだ行に変えていないホイールの回し。プロセスの全ての木で一つ (guest/treemouse.golden の tall と scrolls)。
    wheel: Wheel,
}

impl Trees {
    /// # 契約
    /// - 拒む: 状態の無いウィンドウは `None`
    /// - 後: その状態 @test(sake::guests treeview::the_default_host_matches_windows)
    pub fn get_mut(&mut self, hwnd: Hwnd) -> Option<&mut Control> {
        self.controls.get_mut(&hwnd)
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
    /// Ctrl を押しているか。
    pub control: bool,
    /// 今取り出したメッセージの時刻。
    pub time: u32,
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
            Next::Start(message) | Next::Measured(message, _) | Next::Pressed(message, _) | Next::Displayed(message, _) | Next::Listed(message) => Some(message.hwnd),
            Next::Answer(hwnd, _) | Next::Refit(hwnd, _) | Next::Sized(hwnd) | Next::Remade(hwnd) | Next::Replaced(hwnd) => Some(*hwnd),
            Next::Resumed(running, _) => Some(running.hwnd),
            Next::Mouse(press) => Some(press.hwnd()),
            Next::Fonted(_) | Next::Formatted | Next::Told(_) | Next::Returned | Next::Began(_) | Next::Coloured(_) | Next::Customised(..) | Next::Lettered(..) | Next::Drawn(_) | Next::Focusing(_) | Next::Cue(_) => None,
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
            (Next::Sized(hwnd), Replied::Value(tall)) => messages::sized(state, hwnd, tall.cast_signed()),
            (Next::Remade(hwnd), Replied::Value(font)) => messages::remade(state, hwnd, font),
            (Next::Replaced(hwnd), _) => messages::measure_font(state, hwnd),
            (Next::Formatted, Replied::Value(format)) => messages::formatted(format),
            (Next::Listed(message), Replied::Value(packed)) => items::listed(state, message, packed),
            (Next::Refit(hwnd, old), Replied::Facts(Some(facts))) => messages::finish(held(state.trees, hwnd)?, hwnd, facts, old),
            (Next::Measured(message, pending), Replied::Value(width)) => items::insert::insert(state, message, *pending, width),
            (Next::Told(running), Replied::Told { result, .. }) => Ok(Step::Ask(Call::Facts(running.hwnd), Next::Resumed(running, result))),
            (Next::Resumed(running, result), Replied::Facts(Some(facts))) => notify::advance(state, *running, facts, result),
            (Next::Pressed(message, _), Replied::Told { result, .. }) => keys::answered(state, message, result),
            (Next::Pressed(message, swallowed), Replied::Facts(Some(facts))) => keys::pressed(state, message, swallowed, facts),
            (Next::Displayed(message, wanted), Replied::Told { block, .. }) => items::read::displayed(state, message, *wanted, &block),
            (Next::Answer(_, value), _) | (Next::Returned, Replied::Value(value)) => done(value),
            (Next::Start(_) | Next::Resumed(..) | Next::Pressed(..), Replied::Facts(None)) => refused(Comctl32Case::TreeWindow),
            (Next::Began(painting), Replied::Told { result, block }) => paint::began(state, *painting, result, block),
            (Next::Coloured(painting), Replied::Value(brush)) => paint::coloured(state, *painting, brush),
            (Next::Customised(painting, brush), Replied::Told { result, .. }) => paint::customised(state, *painting, brush, result),
            (Next::Lettered(painting, brush), Replied::Value(tall)) => paint::lettered(state, *painting, brush, tall.cast_signed()),
            (Next::Drawn(painting), _) => paint::drawn(*painting),
            (Next::Mouse(press), reply) => mouse::resume(state, *press, reply),
            (Next::Cue(hwnd), _) => notify::cue(state, hwnd),
            (Next::Focusing(hwnd), _) => Ok(Step::Ask(Call::Focus(hwnd), Next::Answer(hwnd, 0))),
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
