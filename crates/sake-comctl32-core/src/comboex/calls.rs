//! ComboBoxEx32 の手続き (sakecomctl32 の ComboExProc)。
//!
//! Windows 実機 (guest/comboex.golden・comboex6.golden) で測った決まり: ウィンドウは WS_BORDER を外し、中に持ち主の描く
//! ドロップダウンリストのコンボボックスと、その子の Edit を作る。作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送る。高さはいつも
//! 項目の高さと枠の分で、項目を足すと CBEN_INSERTITEM、CB_RESETCONTENT は項目ごとに CBEN_DELETEITEM を親に知らせ、Edit の
//! 文字が変わると CBN_EDITCHANGE の WM_COMMAND を親に送る。

use sake_core::end::Broken;
use sake_geom::Rect;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Step};

use super::{Edited, Item, Items, Look};
use crate::cases::Comctl32Case;
pub use crate::outside::Function;

mod edited;
mod items;
mod proc;
mod sizing;
#[cfg(test)]
mod tests;

pub use proc::ComboExProc;

/// ウィンドウ一つの ComboBoxEx32。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Held {
    /// 項目と選び。
    pub items: Items,
    /// 項目 -1 (選びの欄) に置いた欄。
    pub edited: Edited,
    /// Common-Controls 6 の manifest のあるプロセスのものか。
    pub version6: bool,
    /// 中のコンボボックス。
    pub combo: u32,
    /// 中の Edit。
    pub edit: u32,
    /// 作るときに中の窓に持たせたフォント (WM_GETFONT の答え)。
    pub font: u32,
    /// CBEM_SETIMAGELIST の画像の並び (0 は無い)。
    pub images: u32,
    /// CBEM_SETEXTENDEDSTYLE の旗。
    pub extended: u32,
}

impl Held {
    /// 置き方を決めるもの。
    ///
    /// # 契約
    /// - 後: 版と画像の並びの有無 @test(sake::guests comboex::the_default_host_matches_windows)
    #[must_use]
    pub const fn look(&self) -> Look {
        Look { version6: self.version6, images: self.images != 0 }
    }
}

/// 手続きの借りるもの。
pub struct Combos<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// ウィンドウごとの状態。
    pub combos: &'a mut BTreeMap<u32, Held>,
}

/// 子のウィンドウの親と番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Family {
    /// 親。
    pub parent: Hwnd,
    /// 番号。
    pub id: u32,
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// 子のウィンドウの親と番号。
    Family(Hwnd),
    /// Common-Controls 6 の manifest のあるプロセスか。
    Version6,
    /// ウィンドウの様式から WS_BORDER を外す ([`super::unframed`])。
    Unframe(Hwnd),
    /// 中のコンボボックスと Edit を作る。
    Inner(Hwnd),
    /// 中の窓のフォント (Segoe UI -12) を作る。
    Font,
    /// [`Request::Font`] のフォントを消す。
    DeleteFont(u32),
    /// クライアントの幅。
    Width(Hwnd),
    /// 中のコンボボックスと Edit を置く。
    Seat {
        /// コンボボックスと置く所。
        combo: (u32, Rect<i32>),
        /// Edit と置く所。
        edit: (u32, Rect<i32>),
    },
    /// ウィンドウの矩形。
    Window(Hwnd),
    /// 画像の並びの画像の大きさ。
    ImageSize(u32),
    /// user32 の関数を呼ぶ。
    Call(Function, Vec<u32>),
    /// バイトを置いたヒープのブロックを取る。
    Block(Vec<u8>),
    /// ヒープのブロックを返す。
    Return(u32),
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Family`]。無いウィンドウか子でないウィンドウは `None`。
    Family(Option<Family>),
    /// [`Request::Version6`] と [`Request::Unframe`] (ウィンドウが無ければ偽)。
    Yes(bool),
    /// [`Request::Inner`]。
    Inner {
        /// コンボボックス。
        combo: u32,
        /// Edit。
        edit: u32,
    },
    /// [`Request::Width`]。
    Width(Option<u32>),
    /// [`Request::Window`]。
    Window(Option<Rect<i32>>),
    /// [`Request::ImageSize`]。無い並びは `None`。
    ImageSize(Option<(i32, i32)>),
    /// 呼んだ関数の答えとブロックの番地。
    Value(u32),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Request {
    type Reply = Told;
}

/// 中を置いた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Finish {
    /// 値を返す。
    Answer(u32),
    /// DefWindowProcW を呼ぶ。値は帯、メッセージ、wParam、lParam。
    Default(Hwnd, u32, u32, u32),
}

/// 高さを直すときのもと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Sizing {
    /// 作成の後。高さを直しても直さなくても中を置いて 0。
    Created,
    /// WM_WINDOWPOSCHANGED。直したら 0 (直した後の WM_WINDOWPOSCHANGED が中を置く)、直さなければ中を置いて DefWindowProcW。
    /// 値はメッセージ、wParam、lParam。
    Moved(u32, u32, u32),
    /// CBEM_SETIMAGELIST。直したら前の並び、直さなければ中を置いて前の並び。値は前の並び。
    Images(u32),
}

/// 親への知らせの後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 値を返す。
    Answer(u32),
    /// 残りの項目を CBEN_DELETEITEM で知らせる。
    Delete(Hwnd, Vec<Item>),
    /// CBEN_GETDISPINFOW が戻ったら、親が置いた画像を呼び出し側の COMBOBOXEXITEMW に写して TRUE。
    Filled {
        /// 呼び出し側の COMBOBOXEXITEMW。
        at: u32,
        /// 尋ねた欄の旗。
        mask: u32,
    },
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 呼んだ関数の答えを返す。
    Defaulted,
    /// WM_NCCREATE の様式を外した。値はウィンドウ、wParam、CREATESTRUCT の番地。
    Born(Hwnd, u32, u32),
    /// WM_CREATE の親を尋ねた。
    Creating(Hwnd),
    /// manifest の版を尋ねた。値はウィンドウと親。
    Versioned(Hwnd, Hwnd),
    /// 中を作った。値はウィンドウ、親、版 6 か。
    Inned(Hwnd, Hwnd, bool),
    /// フォントを作った。値はウィンドウと親。
    Fonted(Hwnd, Hwnd),
    /// コンボボックスに WM_SETFONT が戻った。値はウィンドウと親。
    ComboFonted(Hwnd, Hwnd),
    /// Edit に WM_SETFONT が戻った。値はウィンドウと親。
    EditFonted(Hwnd, Hwnd),
    /// Edit の余白を置いた。値はウィンドウと親。
    EditSpaced(Hwnd, Hwnd),
    /// フォントを消した。値は WM_DESTROY のウィンドウ、wParam、lParam。
    Unfonted(Hwnd, u32, u32),
    /// 親の WM_NOTIFYFORMAT が戻った。
    Notified(Hwnd),
    /// WM_COMMAND の相手を尋ねた。値はウィンドウと wParam。
    Commanding(Hwnd, u32),
    /// 高さを直すためにウィンドウの矩形を尋ねた。
    Measuring(Hwnd, Sizing),
    /// SetWindowPos が戻った。
    Sized(Hwnd, Sizing),
    /// 中を置くために幅を尋ねた。
    Widening(Hwnd, Finish),
    /// 中を置いた。
    Seated(Finish),
    /// CBEM_SETIMAGELIST の画像の大きさを尋ねた。値はウィンドウと並び。
    Imaged(Hwnd, u32),
    /// 知らせる相手を尋ねた。値はウィンドウ、番号の欄の無い 12 語、知らせの後。
    Addressing(Hwnd, [u32; 12], After),
    /// 知らせの構造体を置いた。値は親と番号、知らせの後。
    Blocked(Hwnd, u32, After),
    /// CB_SETCURSEL の文字を置いた。値は Edit と番号。
    Chosen(u32, u32),
    /// CBEM_GETITEMW の項目 -1 の文字を Edit から読んだ。値はウィンドウと呼び出し側の COMBOBOXEXITEMW。
    Read(Hwnd, u32),
    /// 呼び出しが戻った。値は返すブロックと、その後。
    Sent(u32, After),
    /// ブロックを返した。
    Returned(After),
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
    refused(Comctl32Case::ComboExMessage)
}

fn lacking() -> Halt {
    refused(Comctl32Case::ComboExWindow)
}

const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("ComboBoxEx32 の手続きの頼みと答えが合わない"))
}

/// ウィンドウ `hwnd` の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウ
/// - 後: その状態 @test(sake::guests comboex::the_default_host_matches_windows)
fn held(combos: &mut BTreeMap<u32, Held>, hwnd: Hwnd) -> Result<&mut Held, Halt> {
    combos.get_mut(&hwnd.0).ok_or_else(lacking)
}

/// DefWindowProcW を呼んで、答えを返す。
fn default(hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Procedure {
    ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, message, wparam, lparam]), Next::Defaulted)
}
