//! 状態の帯の関数: `CreateStatusWindowW` と msctls_statusbar32 の手続き (sakecomctl32 の StatusProc)。
//!
//! Windows 実機 (guest/statusbar.golden・statusbar6.golden) で測った決まり: 作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送り、帯は
//! 親の下の端に親の幅で置く。WM_SIZE (親が大きさを変えた後にアプリが送る) と帯を動かした後も、同じ所へ戻る。

use sake_core::end::Broken;
use sake_geom::{Point, Rect, Size};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Flags, Hwnd, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::paint::Draw;
use super::{STYLE, Status, extent, placing, seat};
use crate::cases::Comctl32Case;

mod creating;
mod drawing;
mod parts;
mod proc;
#[cfg(test)]
mod tests;

pub use proc::StatusProc;

/// SWP_NOZORDER | SWP_NOACTIVATE。
const PLACING: u32 = 0x0014;

/// 手続きの借りるもの。
pub struct Bars<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// ウィンドウごとの帯の状態。
    pub bars: &'a mut BTreeMap<u32, Status>,
}

/// user32 の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    /// CreateWindowExW。
    CreateWindow,
    /// DefWindowProcW。
    DefaultProcedure,
    /// SendMessageW。
    Send,
    /// SetWindowPos。
    SetPos,
    /// InvalidateRect。
    Invalidate,
    /// BeginPaint。
    BeginPaint,
    /// EndPaint。
    EndPaint,
}

/// 親の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parent {
    /// 親。
    pub hwnd: Hwnd,
    /// 親の様式。
    pub style: u32,
    /// 親のクライアントの矩形。
    pub client: Rect<i32>,
}

/// ウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// ウィンドウの今の矩形。
    pub window: Rect<i32>,
    /// ウィンドウのクライアントの矩形。
    pub client: Rect<i32>,
    /// 子なら親。
    pub parent: Option<Parent>,
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// ウィンドウの様子。
    Facts(Hwnd),
    /// Common-Controls 6 の manifest のあるプロセスか。
    Version6,
    /// msctls_statusbar32 のクラスのアトム。
    Atom,
    /// 帯の書体を作る。
    CreateFont,
    /// 書体の tmHeight と tmInternalLeading。
    Metrics(u32),
    /// 書体で空の文字を書くときの高さ。
    Height(u32),
    /// 書体を消す。
    DeleteFont(u32),
    /// user32 の関数を呼ぶ。
    Call(Function, Vec<u32>),
    /// 0 で埋めたヒープのブロックを取る。
    Allocate(u32),
    /// ヒープのブロックを返す。
    Release(u32),
    /// DC に描く。
    Draw {
        /// DC。
        dc: u32,
        /// 文字を書く間だけ選ぶ書体。
        font: Option<u32>,
        /// 描くもの。
        draws: Vec<Draw>,
        /// 区画の文字。
        texts: Vec<Vec<u16>>,
    },
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Facts`]。無いウィンドウは `None`。
    Facts(Option<Facts>),
    /// [`Request::Version6`]。
    Version6(bool),
    /// アトム・書体・高さ・呼んだ関数の答え・ブロックの番地。
    Value(u32),
    /// [`Request::Metrics`]。
    Metrics {
        /// tmHeight。
        tall: i32,
        /// tmInternalLeading。
        leading: i32,
    },
    /// [`Request::Allocate`]。ヒープが尽きたら `None`。
    Block(Option<u32>),
    /// [`Request::Release`]。返せたか。
    Freed(bool),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Request {
    type Reply = Told;
}

/// 作る途中の帯。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Creation {
    /// 帯。
    pub hwnd: Hwnd,
    /// 親。
    pub parent: Hwnd,
    /// 作成の文字。
    pub text: Vec<u16>,
}

/// 画面に出した帯の描画で、描き終えた後に返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Surface {
    /// 呼んだプログラムの DC (WM_PAINT の wParam)。
    Given,
    /// BeginPaint の DC。値は帯と PAINTSTRUCT を置いたブロック。
    Screen(Hwnd, u32),
}

/// 描く途中の帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Painting {
    /// 帯。
    pub hwnd: Hwnd,
    /// DC。
    pub dc: u32,
    /// DC の出どころ。
    pub surface: Surface,
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 呼んだ関数の答えを返す。
    Defaulted,
    /// 呼んだものの答えによらず、値を返す。
    Answered(u32),
    /// クラスを登録した。
    Registered(u32, u32, u32, u32),
    /// 作成の帯の様子を尋ねた。
    Creating(Hwnd, Vec<u16>),
    /// manifest の版を尋ねた。
    Versioned(Creation),
    /// 書体を作った。値は版 6 か。
    Fonted(Creation, bool),
    /// 書体の寸法を尋ねた。値は版 6 かと書体。
    Measured(Creation, bool, u32),
    /// 親の WM_NOTIFYFORMAT が戻った。帯を置く。
    Notified(Hwnd),
    /// 帯の様子を尋ねた。帯を置く。
    Settling(Hwnd),
    /// WM_SETFONT の書体の寸法を尋ねた。値は帯と書体。
    Refonting(Hwnd, u32),
    /// 前の書体を消した。版 6 でなければ帯を置く。
    Refonted(Hwnd),
    /// SB_GETRECT の帯の様子を尋ねた。値は帯、区画の番号、書く番地。
    Locating(Hwnd, u32, u32),
    /// WM_ERASEBKGND の帯の様子を尋ねた。値は帯と DC。
    Erasing(Hwnd, u32),
    /// PAINTSTRUCT のブロックを取った。
    Allocated(Hwnd),
    /// BeginPaint が戻った。値は帯とブロック。
    Began(Hwnd, u32),
    /// 描く帯の様子を尋ねた。
    Facing(Painting),
    /// 描く書体の高さを尋ねた。値はつまみの幅と帯の大きさ。
    Heighted(Painting, i32, i32, i32),
    /// 描いた。
    Drawn(Surface),
    /// EndPaint が戻った。値はブロック。
    Ended(u32),
    /// ブロックを返した。
    Released,
}

type Procedure = Result<Step<Request, Next>, Halt>;

const fn ask(request: Request, next: Next) -> Procedure {
    Ok(Step::Ask(request, next))
}

const fn done(value: u32) -> Procedure {
    Ok(Step::Done(Answer::new(value)))
}

fn refused(case: Comctl32Case) -> Halt {
    Halt::Refused(case.into())
}

fn lacking() -> Halt {
    refused(Comctl32Case::StatusWindow)
}

/// ウィンドウ `hwnd` の帯の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウ
/// - 後: その状態 @test(sake::guests statusbar::the_default_host_matches_windows)
fn held(bars: &mut BTreeMap<u32, Status>, hwnd: Hwnd) -> Result<&mut Status, Halt> {
    bars.get_mut(&hwnd.0).ok_or_else(lacking)
}

/// 帯を親の下の端へ置く。もうそこにあれば何も呼ばない。
///
/// # 契約
/// - 拒む: 状態の無い帯か、親の無い帯
/// - 後: SetWindowPos か 0 @test(sake::guests statusbar::the_default_host_matches_windows)
fn settle(bars: &mut BTreeMap<u32, Status>, hwnd: Hwnd, facts: Option<Facts>) -> Procedure {
    let height = held(bars, hwnd)?.height;
    let facts = facts.ok_or_else(lacking)?;
    let client = facts.parent.ok_or_else(lacking)?.client;
    let seat = seat(extent(client), height);
    if facts.window == seat.wrapped(Point { x: client.left, y: client.top }) {
        return done(0);
    }
    let [x, y, width, height] = placing(seat);
    ask(Request::Call(Function::SetPos, vec![hwnd.0, 0, x, y, width, height, PLACING]), Next::Answered(0))
}

/// `CreateStatusWindowW(様式, 文字, 親, 番号)`: msctls_statusbar32 の子を作り、そのハンドル。
pub struct CreateStatusWindow;

impl Operation for CreateStatusWindow {
    type Args = (Flags, Va, Hwnd, Number);
    type State<'a> = Bars<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(_: Bars<'_>, (style, text, parent, id): Self::Args) -> Procedure {
        if style.0 != STYLE {
            return Err(refused(Comctl32Case::StatusStyle));
        }
        ask(Request::Atom, Next::Registered(style.0, text.get(), parent.0, id.0))
    }

    fn resume(_: Bars<'_>, next: Next, reply: Told) -> Procedure {
        match (next, reply) {
            (Next::Registered(style, text, parent, id), Told::Value(class)) => {
                let args = vec![0, class, text, style, 0, 0, 0, 0, parent, id, 0, 0];
                ask(Request::Call(Function::CreateWindow, args), Next::Defaulted)
            }
            (Next::Defaulted, Told::Value(value)) => done(value),
            _ => Err(mismatched()),
        }
    }
}

const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("状態の帯の頼みと答えが合わない"))
}

/// 幅と高さの大きさ。
const fn sized(width: i32, height: i32) -> Size<i32> {
    Size { width, height }
}
