//! ToolbarWindow32 の手続き (sakecomctl32 の ToolbarProc) と `CreateToolbarEx`。
//!
//! Windows 実機 (guest/toolbar.golden・toolbar6.golden) で測った決まり: 作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送り、
//! CCS_TOP と (TBSTYLE_FLAT なら) TBSTYLE_TRANSPARENT を様式に足し、CCS_NORESIZE がなければ親の幅と自分の高さに広がる。
//! CCS_NODIVIDER がなければ上の 2 画素は非クライアント。

use sake_core::end::Broken;
use sake_geom::{Rect, Size};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Step};

use super::paint::{Draw, Ground};
use super::{Button, Counted, Label, Toolbar};
use crate::cases::Comctl32Case;
pub use crate::outside::Function;

mod buttons;
mod ex;
mod painting;
mod proc;
mod settling;
#[cfg(test)]
mod tests;

pub use ex::CreateToolbarEx;
pub use proc::ToolbarProc;

/// ウィンドウ一つの帯。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Bar {
    /// ボタンと画像の並び。
    pub state: Toolbar,
    /// 帯の書体。
    pub font: u32,
    /// 書体が WM_SETFONT で渡されたアプリのものか (帯は消さない)。
    pub lent: bool,
    /// TB_GETSTYLE の答える様式: 作成の後の窓の様式で、WM_STYLECHANGED だけが替える。ShowWindow の WS_VISIBLE の上げ下げは
    /// 映らない (guest/toolbarshow.golden の style)。
    pub style: u32,
}

/// 手続きの借りるもの。
pub struct Bars<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// ウィンドウごとの帯。
    pub bars: &'a mut BTreeMap<u32, Bar>,
}

/// ウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 様式。
    pub style: u32,
    /// ウィンドウの矩形。
    pub window: Rect<i32>,
    /// 子なら親。
    pub parent: Option<Hwnd>,
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// ウィンドウの様子。
    Seen(Hwnd),
    /// クライアントの幅と高さ。
    Client(Hwnd),
    /// Common-Controls 6 の manifest のあるプロセスか。
    Version6,
    /// ウィンドウの様式に帯の様式を足す ([`super::added`])。
    Restyle {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 帯が持つ様式。
        own: u32,
        /// CREATESTRUCT の様式。
        created: u32,
    },
    /// 帯の書体を作る。
    CreateFont,
    /// 書体を消す。
    DeleteFont(u32),
    /// 書体で UTF-16 の文字を ANSI にして測る。
    Measure {
        /// 書体。
        font: u32,
        /// 文字。
        units: Vec<u16>,
    },
    /// 画像の並びの画像の大きさ。
    ImageSize(u32),
    /// ToolbarWindow32 のクラスのアトム。
    Atom,
    /// 他の DLL の関数を呼ぶ。
    Call(Function, Vec<u32>),
    /// 非クライアントの仕切り線を描く。上の線と下の線の矩形。
    Divider(Hwnd, [Rect<i32>; 2]),
    /// DC の矩形を面の色で塗る。
    Face {
        /// DC。
        dc: u32,
        /// 左・上・右・下。
        rect: [i32; 4],
    },
    /// DC に帯のボタンを描く。
    Paint {
        /// DC。
        dc: u32,
        /// 帯の書体。
        font: u32,
        /// 画像の並び。
        images: u32,
        /// 描くもの。
        draws: Vec<Draw>,
        /// ボタンごとの文字。
        texts: Vec<Option<Vec<u8>>>,
    },
    /// 0 で埋めたヒープのブロックを取る。
    Allocate(u32),
    /// ヒープのブロックを返す。
    Release(u32),
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Seen`]。無いウィンドウは `None`。
    Seen(Option<Seen>),
    /// [`Request::Client`]。無いウィンドウは `None`。
    Client(Option<(u32, u32)>),
    /// [`Request::Version6`]。
    Version6(bool),
    /// [`Request::Restyle`]。子の親と、足す前の様式。無いウィンドウと子でないウィンドウは `None`。
    Restyled(Option<(Hwnd, u32)>),
    /// 書体・アトム・呼んだ関数の答え。
    Value(u32),
    /// [`Request::Measure`]。ANSI にできない文字は `None`。
    Label(Option<Label>),
    /// [`Request::ImageSize`]。無い並びは `None`。
    ImageSize(Option<Size<i32>>),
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

/// 何のために描くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Aim {
    /// アプリの渡した DC への WM_PAINT。
    Sent,
    /// 版 5.82 の WM_ERASEBKGND。
    Erase,
    /// 画面への WM_PAINT。
    Screen {
        /// PAINTSTRUCT のブロック。
        paint: u32,
    },
}

/// 一回の描画。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 帯。
    pub hwnd: Hwnd,
    /// 描く DC。
    pub dc: u32,
    /// 作業のブロック。
    pub block: u32,
    /// 帯の親。
    pub parent: u32,
    /// 帯のコントロールの番号。
    pub id: u32,
    /// 何のためか。
    pub aim: Aim,
    /// 描いているバッファ (無ければ 0)。
    pub buffer: u32,
}

/// 作成の窓の後に置くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    /// TBBUTTON の配列。
    pub list: u32,
    /// ボタンの数。
    pub count: u32,
    /// Windows の画像の番号。
    pub images: u32,
}

/// TB_ADDBUTTONSW の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Adding {
    /// 帯。
    pub hwnd: Hwnd,
    /// ボタンの数。
    pub count: u32,
    /// TBBUTTON の配列。
    pub list: u32,
    /// 読んだボタン。
    pub added: Vec<Button>,
}

/// 作成の途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Creation {
    /// 帯。
    pub hwnd: Hwnd,
    /// 版 6 か。
    pub version6: bool,
    /// CREATESTRUCT の様式。
    pub created: u32,
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 呼んだ関数の答えを返す。
    Defaulted,
    /// 呼んだものの答えによらず、値を返す。
    Answered(u32),
    /// WM_CREATE の版を尋ねた。値は帯と様式。
    Versioned(Hwnd, u32),
    /// 様式を足した。
    Restyled(Creation, u32),
    /// 書体を作った。値は作成、親、TB_GETSTYLE の様式。
    Fonted(Creation, Hwnd, u32),
    /// 親の WM_NOTIFYFORMAT が戻った。
    Notified(Hwnd),
    /// 大きさを決めるためにウィンドウを尋ねた。値は帯、数えるもの、答え。
    Settling(Hwnd, Counted, u32),
    /// 親のクライアントを尋ねた。値は帯、答え、様式、高さ。
    Placing(Hwnd, u32, u32, i32),
    /// WM_NCCALCSIZE の様式を尋ねた。値は矩形の番地。
    Framing(u32),
    /// WM_NCPAINT のウィンドウを尋ねた。値は帯。
    Dividing(Hwnd),
    /// WM_ERASEBKGND (版 6) のウィンドウを尋ねた。値は DC。
    Backing(u32),
    /// TB_SETIMAGELIST の画像の大きさを尋ねた。値は帯と並び。
    Imaged(Hwnd, u32),
    /// TB_GETITEMRECT のウィンドウを尋ねた。値は帯、番号、書く番地。
    Locating(Hwnd, u32, u32),
    /// 文字を測った。値は途中と、読んだボタン。
    Measured(Adding, Button),
    /// クラスを登録した。値は置くもの、様式、番号、親。
    Registered(Pending, u32, u32, u32),
    /// CreateWindowExW が戻った。
    Created(Pending),
    /// PAINTSTRUCT のブロックを取った。
    ScreenAllocated(Hwnd),
    /// BeginPaint が戻った。値は帯とブロック。
    Began(Hwnd, u32),
    /// 描画の作業のブロックを取った。値は帯、DC、何のためか。
    Allocated(Hwnd, u32, Aim),
    /// 描画の始めにウィンドウを尋ねた。
    Starting(Job),
    /// バッファにする大きさを尋ねた。
    Sizing(Job),
    /// BeginBufferedPaint が戻った。
    Buffered(Job),
    /// GetParent が戻った。
    Parented(Job),
    /// GetDlgCtrlID が戻った。
    Identified(Job),
    /// 親に塗らせるかを決めるためにウィンドウを尋ねた。
    Asking(Job),
    /// MapWindowPoints が戻った。
    Mapped(Job),
    /// 親の DC の原点をずらした。
    Shifted(Job, u32),
    /// 親の WM_ERASEBKGND が戻った。
    Erased(Job, u32),
    /// 親の DC の原点を戻した。
    Restored(Job, u32),
    /// 地を決めるためにウィンドウを尋ねた。値は親の答え。
    Grounding(Job, u32),
    /// 版 5.82 の地を塗った。
    Cleared(Job),
    /// 通知の大きさを尋ねた。
    Noticing(Job, Ground),
    /// 親の NM_CUSTOMDRAW が戻った。
    CustomDrawn(Job, Ground),
    /// 描く帯の様式を尋ねた。
    Facing(Job, Ground),
    /// 描く帯の大きさを尋ねた。値は様式。
    Sized(Job, Ground, u32),
    /// 描いた。
    Drawn(Job),
    /// EndBufferedPaint が戻った。
    Ended(Job),
    /// 作業のブロックを返した。
    Freed(Job),
    /// EndPaint が戻った。値はブロック。
    ScreenEnded(u32),
    /// PAINTSTRUCT のブロックを返した。
    ScreenFreed,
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

fn message() -> Halt {
    refused(Comctl32Case::ToolbarMessage)
}

fn lacking() -> Halt {
    refused(Comctl32Case::ToolbarWindow)
}

const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("ツールバーの手続きの頼みと答えが合わない"))
}

/// ウィンドウ `hwnd` の帯。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウ
/// - 後: その帯 @test(sake::guests toolbar::the_default_host_matches_windows)
fn held(bars: &mut BTreeMap<u32, Bar>, hwnd: Hwnd) -> Result<&mut Bar, Halt> {
    bars.get_mut(&hwnd.0).ok_or_else(lacking)
}
