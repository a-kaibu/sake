//! ReBarWindow32 のウィンドウの手続き (sakecomctl32 の RebarProc)。
//!
//! Windows 実機 (guest/rebar.golden・rebar6.golden) で測った決まり: 作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送る。版 6 は
//! WS_BORDER を外し、版 5.82 は WS_BORDER の枠を 2 画素にする。帯を足すときと幅が変わるときは、帯ごとの RBN_CHILDSIZE を親に送って
//! 子を置き、高さが変われば自分の高さを変えて RBN_HEIGHTCHANGE を送り、もう一度子を置く。

use sake_core::end::Broken;
use sake_geom::{Rect, Size};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Step as Progress};

use super::paint::Fill;
use super::{Band, Rebar, Step};
use crate::cases::Comctl32Case;
pub use crate::outside::Function;

mod bands;
mod painting;
mod proc;
mod walk;
#[cfg(test)]
mod tests;

pub use painting::{Announcing, Screen, Then};
pub use proc::RebarProc;

/// 手続きの借りるもの。
pub struct Rebars<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// ウィンドウごとの帯の状態。
    pub bars: &'a mut BTreeMap<u32, Rebar>,
}

/// 子のウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 様式。
    pub style: u32,
    /// ウィンドウの矩形。
    pub window: Rect<i32>,
    /// 親。
    pub parent: Hwnd,
    /// 番号。
    pub id: u32,
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// 子のウィンドウの様子。
    Seen(Hwnd),
    /// Common-Controls 6 の manifest のあるプロセスか。
    Version6,
    /// ウィンドウの様式から、作成の様式 `created` にあって `kept` に無いビットを外す。
    Restyle {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// CREATESTRUCT の様式。
        created: u32,
        /// 帯が持つ様式。
        kept: u32,
    },
    /// 子のウィンドウの親。
    Parent(Hwnd),
    /// comctl32 の ComboBoxEx32 か。
    ComboBox(Hwnd),
    /// 子を帯へ付け替える。
    Adopt {
        /// 子。
        child: Hwnd,
        /// 帯。
        parent: Hwnd,
    },
    /// クライアントの大きさ。
    Client(Hwnd),
    /// user32 の関数を呼ぶ。
    Call(Function, Vec<u32>),
    /// バイトを置いたヒープのブロックを取る。
    Block(Vec<u8>),
    /// ヒープのブロックを返す。
    Return(u32),
    /// 非クライアントの枠を塗る。
    Frame {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 塗るもの (ウィンドウの左上からの座標)。
        fills: Vec<Fill>,
    },
    /// DC を塗る。
    Draw {
        /// DC。
        dc: u32,
        /// 塗るもの。
        fills: Vec<Fill>,
    },
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Seen`]。無いウィンドウか子でないウィンドウは `None`。
    Seen(Option<Seen>),
    /// [`Request::Version6`] と [`Request::ComboBox`] と [`Request::Restyle`] (ウィンドウが無ければ偽)。
    Yes(bool),
    /// [`Request::Parent`]。
    Parent(Option<Hwnd>),
    /// [`Request::Client`]。
    Client(Option<Size<i32>>),
    /// 呼んだ関数の答えとブロックの番地。
    Value(u32),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Request {
    type Reply = Told;
}

/// 進んでいる並べ直し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 帯。
    pub hwnd: Hwnd,
    /// する歩み。
    pub steps: Vec<Step>,
    /// 次の歩みの番号。
    pub next: usize,
    /// 終わったときの答え。
    pub answer: u32,
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 呼んだ関数の答えを返す。
    Defaulted,
    /// 親へ送ったメッセージ (WM_NOTIFYFORMAT と、中継する WM_COMMAND と WM_DRAWITEM と WM_MEASUREITEM) が戻った。0 を返す。
    Notified,
    /// 子から受けたメッセージを中継するために帯の親を尋ねた。値はメッセージと wParam と lParam。
    Forwarding(u32, u32, u32),
    /// WM_NCCREATE の版を尋ねた。値は帯、wParam、CREATESTRUCT の番地、様式。
    Born(Hwnd, u32, u32, u32),
    /// WM_NCCREATE の様式を外した。値は帯、wParam、CREATESTRUCT の番地、版 6 か。
    Restyled(Hwnd, u32, u32, bool),
    /// WM_CREATE の帯の様子を尋ねた。
    Creating(Hwnd),
    /// WM_NCCALCSIZE の帯の様子を尋ねた。値は矩形の番地。
    Framing(u32),
    /// RB_INSERTBANDW の子の親を尋ねた。
    Parented(Hwnd, Band),
    /// 子が ComboBoxEx32 かを尋ねた。
    Checked(Hwnd, Band),
    /// 子を付け替えた。
    Adopted(Hwnd, Band),
    /// 並べ直すために帯の様子を尋ねた。値は帯、WM_SIZE か、答え。
    Arranging(Hwnd, bool, u32),
    /// 歩みのために帯の様子を尋ねた。
    Stepping(Walk),
    /// SetWindowPos が戻った。
    Stepped(Walk),
    /// 知らせの構造体を置いた。値は子を置く帯の番号と親と番号。
    Blocked(Walk, Option<u32>, Hwnd, u32),
    /// 親への知らせが戻った。値は構造体の番地と、子を置く帯の番号。
    Sent(Walk, u32, Option<u32>),
    /// 知らせの構造体を返した。値は置く子の矩形。
    Returned(Walk, u32, [u32; 4]),
    /// ReBar への描画を終えた。
    Erased,
    /// WM_ERASEBKGND の大きさを尋ねた。値は帯と DC。
    Erasing(Hwnd, u32),
    /// 画面の絵の途中。
    Screen(Screen),
}

type Procedure = Result<Progress<Request, Next>, Halt>;

const fn ask(request: Request, next: Next) -> Procedure {
    Ok(Progress::Ask(request, next))
}

const fn done(value: u32) -> Procedure {
    Ok(Progress::Done(Answer::new(value)))
}

fn refused(case: Comctl32Case) -> Halt {
    Halt::Refused(case.into())
}

fn message() -> Halt {
    refused(Comctl32Case::RebarMessage)
}

fn lacking() -> Halt {
    refused(Comctl32Case::RebarWindow)
}

const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("ReBar の手続きの頼みと答えが合わない"))
}

/// ウィンドウ `hwnd` の帯の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウ
/// - 後: その状態 @test(sake::guests rebar::the_default_host_matches_windows)
fn held(bars: &mut BTreeMap<u32, Rebar>, hwnd: Hwnd) -> Result<&mut Rebar, Halt> {
    bars.get_mut(&hwnd.0).ok_or_else(lacking)
}
