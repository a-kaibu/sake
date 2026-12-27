//! SysListView32 (comctl32 5.82) の、隠れたレポート表示の一覧の手続き。
//!
//! Windows 実機 (guest/listview.golden) で測った決まり:
//! - WM_CREATE は、親に WM_NOTIFYFORMAT (NF_QUERY) と WM_QUERYUISTATE を送る。知らせは ANSI の番号で、wParam は一覧の id。
//! - 項目の状態の変え方と順は [`sake_user32_core::listview`]。
//! - 列を範囲の外の位置に足すと終わりに足し、範囲の外の列の幅は終わりの列の幅。
//! - 文字を渡していない副項目と LPSTR_TEXTCALLBACK の項目は、読むたびに親に LVN_GETDISPINFO で問う。
//! - LVN_INSERTITEM の欄は番号だけ。状態を持たせて足すと、CHANGING と CHANGED を INSERTITEM の前に送る。
//! - LVM_DELETEALLITEMS と破棄は LVN_DELETEALLITEMS を送り、親が 0 を返せば終わりの項目から順に LVN_DELETEITEM を送る。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake_user32_core::listview::{self as model, Change, Plan, Target, Wanted};
use sake_user32_core::listview::scroll::{Height, RowHeight, View, Width};
use sake_user32_core::listview::label::{self, Label};
use sake_user32_core::listview::mouse::{self, Button, Clicked, Focusing};
use sake_geom::Point;
use sake_gdi32::Hgdi;

use sake_user32_core::listview::keys::{self, Follow, Held, Key, Listing, Phase, Pressed, Swallow};
use sake::host::Vk;
use crate::User;
use crate::cases::User32Case;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::child::WM_PARENTNOTIFY;
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::input::{WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP};
use super::super::message::{Filter, Message, Target as Wanting};
use super::super::msg::Dispatcher;
use super::super::retrieve::{How, Out, Retrieve};
use super::super::input::api::WM_CHAR;
use super::super::derived::WM_QUERYUISTATE;
use super::super::defproc::{NF_QUERY, NFR_ANSI, WM_NOTIFY, WM_NOTIFYFORMAT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a, WM_SHOWWINDOW};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Done, Param, Send, Step, Words};
use kome::ThreadId;
use super::{Inherited, Holder, application, holder, text_at};
use super::tab::cut;

const API: &str = "ListViewProc";
/// SysListView32 の名前を比べるための形。
pub(crate) const CLASS_KEY: &[u8] = b"SYSLISTVIEW32";

/// LVM_*。
const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_GETITEMA: u32 = 0x1005;
const LVM_SETITEMA: u32 = 0x1006;
const LVM_INSERTITEMA: u32 = 0x1007;
const LVM_DELETEITEM: u32 = 0x1008;
const LVM_DELETEALLITEMS: u32 = 0x1009;
const LVM_GETNEXTITEM: u32 = 0x100C;
const LVM_INSERTCOLUMNA: u32 = 0x101B;
const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
const LVM_SETITEMSTATE: u32 = 0x102B;
const LVM_GETITEMSTATE: u32 = 0x102C;
const LVM_GETITEMTEXTA: u32 = 0x102D;
const LVM_SETITEMTEXTA: u32 = 0x102E;
const LVM_GETSELECTEDCOUNT: u32 = 0x1032;
const LVM_GETITEMRECT: u32 = 0x100E;
const LVM_ENSUREVISIBLE: u32 = 0x1013;
const LVM_GETTOPINDEX: u32 = 0x1027;
const LVM_GETCOUNTPERPAGE: u32 = 0x1028;
/// LVM_GETITEMRECT の、行の全体。
const LVIR_BOUNDS: u32 = 0;
const LVIR_ICON: u32 = 1;
const LVIR_LABEL: u32 = 2;
const LVIR_SELECTBOUNDS: u32 = 3;
const LVM_HITTEST: u32 = 0x1012;
const LVM_GETSTRINGWIDTHA: u32 = 0x1011;
const LVHT_NOWHERE: u32 = 0x0001;
const LVHT_ONITEMLABEL: u32 = 0x0004;
/// 一覧の既定のフォントの高さ (Segoe UI 9 ポイント、96 DPI)。
const DEFAULT_HEIGHT: i32 = -12;
const LVM_GETSELECTIONMARK: u32 = 0x1042;
const LVM_SETSELECTIONMARK: u32 = 0x1043;

/// LVN_* (ANSI の知らせの番号)。
const LVN_ITEMCHANGING: u32 = 0xFFFF_FF9C;
const LVN_ITEMCHANGED: u32 = 0xFFFF_FF9B;
const LVN_INSERTITEM: u32 = 0xFFFF_FF9A;
const LVN_DELETEITEM: u32 = 0xFFFF_FF99;
const LVN_DELETEALLITEMS: u32 = 0xFFFF_FF98;
const LVN_GETDISPINFOA: u32 = 0xFFFF_FF6A;
const LVN_KEYDOWN: u32 = 0xFFFF_FF65;
const LVN_ITEMACTIVATE: u32 = 0xFFFF_FF8E;
const NM_RETURN: u32 = 0xFFFF_FFFC;
const NM_CLICK: u32 = 0xFFFF_FFFE;
const NM_DBLCLK: u32 = 0xFFFF_FFFD;
const NM_RCLICK: u32 = 0xFFFF_FFFB;
const NM_RDBLCLK: u32 = 0xFFFF_FFFA;
const NM_SETFOCUS: u32 = 0xFFFF_FFF9;
const NM_KILLFOCUS: u32 = 0xFFFF_FFF8;
const NM_RELEASEDCAPTURE: u32 = 0xFFFF_FFF0;
const WM_SETFOCUS: u32 = 0x0007;
const WM_KILLFOCUS: u32 = 0x0008;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_RBUTTONDBLCLK: u32 = 0x0206;
/// 他のボタンのメッセージの終わり (WM_MOUSEWHEEL の手前)。
const WM_MBUTTONDBLCLK: u32 = 0x0209;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_IME_SETCONTEXT: u32 = 0x0281;
const WM_IME_NOTIFY: u32 = 0x0282;
/// DLGC_WANTARROWS と DLGC_WANTCHARS。
const DLGC_WANTS: u32 = 0x0081;
/// 仮想キー。
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;

/// LVIF_*。
const LVIF_TEXT: u32 = 0x0001;
const LVIF_PARAM: u32 = 0x0004;
const LVIF_STATE: u32 = 0x0008;
/// LVCF_FMT・LVCF_WIDTH・LVCF_TEXT。
const LVCF_MEASURED: u32 = 0x0007;
/// LVS_REPORT。
const LVS_REPORT: u32 = 0x0001;
/// LPSTR_TEXTCALLBACK。
const CALLBACK: u32 = u32::MAX;
/// 全ての項目と、無い項目 (-1)。
const NONE: u32 = u32::MAX;
/// LVITEMA の測った欄の語の数。
const ITEM_WORDS: usize = 9;
/// NMLVDISPINFOA の LVITEMA の残りの欄 (iIndent から iGroup まで)。
const ITEM_REST: usize = 6;

/// 列一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Column {
    /// 見出しの文字。
    #[save(1)]
    text: Vec<u8>,
    /// 幅。
    #[save(2)]
    width: u32,
    /// LVCFMT_*。
    #[save(3)]
    format: u32,
}

/// 項目一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Row {
    /// 項目と副項目の文字 (無いものは親に問う)。
    #[save(1)]
    cells: Vec<Option<Vec<u8>>>,
    /// LVIS_*。
    #[save(2)]
    state: u32,
    /// 利用者の値。
    #[save(3)]
    param: u32,
}

/// 一覧の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct ListView {
    /// 列 (並びの順)。
    #[save(1)]
    columns: Vec<Column>,
    /// 項目 (並びの順)。
    #[save(2)]
    rows: Vec<Row>,
    /// 一つしか選べないか (LVS_SINGLESEL)。
    #[save(3)]
    single: bool,
    /// id (知らせの idFrom と wParam)。
    #[save(4)]
    id: u32,
    /// 知らせを受ける親。
    #[save(5)]
    parent: u32,
    /// WM_SETFONT で覚えたフォント (0 は一覧の既定のフォント)。
    #[save(6)]
    font: u32,
    /// 選びの起点。
    #[save(7, absent = None)]
    mark: Option<u32>,
    /// 先頭の行。`None` は、行の高さを測っていないフォントの一覧を動かして分からない。
    #[save(8, absent = Some(0))]
    top: Option<u32>,
    /// この後で受け流す文字の数。
    #[save(9, absent = Swallow::default())]
    swallow: Swallow,
    /// 初めて要るときに作る、一覧の既定のフォント (0 はまだ無い)。
    #[save(10, absent = 0)]
    own_font: u32,
    /// 行の高さ (画素)。
    #[save(11, absent = 16)]
    line: u32,
    /// ボタンが離れるのを待っている押し方。
    #[save(12, absent = None)]
    pressing: Option<Pressing>,
}

/// ボタンが離れるのを待つ一覧。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Pressing {
    /// 押した所の画面の座標。
    #[save(2)]
    x: i32,
    /// 押した所の画面の座標。
    #[save(3)]
    y: i32,
    /// 離れた後の段。
    #[save(4)]
    rest: Vec<Step>,
}

/// 押されたボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mouse {
    /// クライアントの座標。
    #[save(1)]
    x: i16,
    /// クライアントの座標。
    #[save(2)]
    y: i16,
    /// 右のボタンか。
    #[save(3)]
    right: bool,
    /// ダブルクリックか。
    #[save(4)]
    double: bool,
    /// Shift と Ctrl。
    #[save(5)]
    held: Held,
}

impl ListView {
    fn states(&self) -> Vec<u32> {
        self.rows.iter().map(|row| row.state).collect()
    }

    fn count(&self) -> Result<u32, End> {
        u32::try_from(self.rows.len()).map_err(|_| sake::win::state("一覧の項目の数が 32 ビットを超えた"))
    }

    fn row(&self, item: u32) -> Option<&Row> {
        self.rows.get(sake::guest::host_len(item))
    }

    fn row_mut(&mut self, item: u32) -> Option<&mut Row> {
        self.rows.get_mut(sake::guest::host_len(item))
    }
}

impl Row {
    fn cell(&self, subitem: u32) -> Option<&Vec<u8>> {
        self.cells.get(sake::guest::host_len(subitem)).and_then(Option::as_ref)
    }

    fn set_cell(&mut self, subitem: u32, text: Option<Vec<u8>>) {
        let at = sake::guest::host_len(subitem);
        if self.cells.len() <= at {
            self.cells.resize(at.saturating_add(1), None);
        }
        if let Some(cell) = self.cells.get_mut(at) {
            *cell = text;
        }
    }
}

/// 親へ送る NMLISTVIEW の中身 (送るときの一覧の状態で作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Note {
    /// LVN_ITEMCHANGING (状態)。
    #[save(1)]
    Changing(#[save(1)] Change),
    /// LVN_ITEMCHANGED (状態)。`was` は変える前の、変える欄の値。
    #[save(2)]
    Changed {
        #[save(1)]
        change: Change,
        #[save(2)]
        was: u32,
    },
    /// 文字か利用者の値を替える前後の知らせ。
    #[save(3)]
    Edited {
        /// 項目。
        #[save(1)]
        item: u32,
        /// 後の知らせか。
        #[save(2)]
        after: bool,
        /// uChanged。
        #[save(3)]
        changed: u32,
    },
    /// LVN_INSERTITEM。
    #[save(4)]
    Inserted(#[save(1)] u32),
    /// LVN_DELETEITEM。
    #[save(5)]
    Deleting(#[save(1)] u32),
    /// LVN_DELETEALLITEMS。
    #[save(6)]
    DeletingAll,
    /// LVN_KEYDOWN。
    #[save(7)]
    Key(#[save(1)] u32),
    /// NM_RETURN。
    #[save(8)]
    Return,
    /// LVN_ITEMACTIVATE。
    #[save(9)]
    Activate(#[save(1)] Held),
    /// NMHDR だけの知らせ。
    #[save(10)]
    Plain(#[save(1)] u32),
    /// マウスの知らせ (NMITEMACTIVATE)。
    #[save(11)]
    Clicked {
        /// 知らせの番号。
        #[save(1)]
        code: u32,
        /// 項目 (無ければ -1)。
        #[save(2)]
        item: u32,
        /// 副項目 (ラベルの外の列の外は -1)。
        #[save(3)]
        subitem: i16,
        /// 押した所。
        #[save(4)]
        x: i16,
        /// 押した所。
        #[save(5)]
        y: i16,
        /// LVKF_*。
        #[save(6)]
        flags: u32,
    },
}

/// 親に文字を問う NMLVDISPINFO の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ask {
    /// 項目。
    #[save(1)]
    item: u32,
    /// 副項目。
    #[save(2)]
    subitem: u32,
    /// 呼び出し側の入れ物。
    #[save(3)]
    buffer: u32,
    /// 入れ物の大きさ。
    #[save(4)]
    room: u32,
}

/// 親の答えを待って進める段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Act {
    /// 組を始める。`counts` なら、拒まれた呼び出しは FALSE。
    #[save(1)]
    Start {
        #[save(1)]
        plan: Plan,
        #[save(2)]
        counts: bool,
    },
    /// 相手の CHANGING の答えを受けた。
    #[save(2)]
    Asked {
        #[save(1)]
        plan: Plan,
        #[save(2)]
        counts: bool,
    },
    /// フォーカスを手放す項目の CHANGING の答えを受けた。
    #[save(3)]
    Released {
        #[save(1)]
        plan: Plan,
        #[save(2)]
        counts: bool,
    },
    /// 状態を `apply` で変えて、違えば `told` の欄の CHANGED を送る。
    #[save(4)]
    Commit {
        #[save(1)]
        apply: Change,
        #[save(2)]
        told: Change,
    },
    /// LVM_SETITEMA の CHANGING の答えを受けた。
    #[save(5)]
    Edit {
        #[save(1)]
        item: u32,
        #[save(2)]
        mask: u32,
        #[save(3)]
        subitem: u32,
        #[save(4)]
        text: u32,
        #[save(5)]
        param: u32,
    },
    /// 親の答えた文字を入れ物へ写す。`length` なら写した長さ、他は TRUE を答える。
    #[save(6)]
    Copy {
        #[save(1)]
        buffer: u32,
        #[save(2)]
        room: u32,
        #[save(3)]
        length: bool,
    },
    /// LVN_DELETEALLITEMS を送る。
    #[save(7)]
    DeleteAll,
    /// LVN_DELETEALLITEMS の答えを受けた。
    #[save(8)]
    Cleared,
    /// 終わりの項目を消す。
    #[save(9)]
    DropLast,
    /// 知らせ終えた項目を消す。
    #[save(10)]
    Remove(#[save(1)] u32),
    /// 項目を足した後の LVN_INSERTITEM。
    #[save(11)]
    Inserted(#[save(1)] u32),
    /// LVN_KEYDOWN の答えを受けた。親が 0 を返せばキーの動きをする。
    #[save(12)]
    Pressed {
        #[save(1)]
        vk: u32,
        #[save(2)]
        held: Held,
    },
    /// 選んだ項目の選びを全て外す。
    #[save(13)]
    Clear,
    /// フォーカスを外す CHANGING を送る。
    #[save(14)]
    Release {
        #[save(1)]
        item: u32,
        #[save(2)]
        then: Follow,
    },
    /// その答えを受けた。
    #[save(15)]
    Unfocus {
        #[save(1)]
        change: Change,
        #[save(2)]
        then: Follow,
    },
    /// フォーカスを手放した後の動き。
    #[save(16)]
    Follow(#[save(1)] Follow),
    /// キーの動きの後で、項目を見えるようにする。
    #[save(17)]
    Show(#[save(1)] u32),
    /// マウスを捕まえて放し、WM_CAPTURECHANGED と NM_RELEASEDCAPTURE を送る。
    #[save(18)]
    Grab(#[save(1)] Mouse),
    /// 押した所の手順を行う。
    #[save(19)]
    Click(#[save(1)] Mouse),
    /// ボタンが離れるまで捕まえる。
    #[save(20)]
    Capture,
    /// 捕まえを放して WM_CAPTURECHANGED を送る。
    #[save(21)]
    Uncapture,
    /// フォーカスを取る。
    #[save(22)]
    TakeFocus,
    /// フォーカスが `item` に残っていれば、その選びを外す。
    #[save(23)]
    Settle(#[save(1)] u32),
    /// NM_RCLICK の答えを受けた。0 なら WM_CONTEXTMENU を自分へ送る。
    #[save(24)]
    Context {
        /// 画面の座標。
        #[save(1)]
        x: i32,
        /// 画面の座標。
        #[save(2)]
        y: i32,
    },
}

/// CreateWindowExA で作る SysListView32。
///
/// # 契約
/// - 拒む: [`super::super::child::create_of`] の拒むものなら `End`
/// - 後: クラスを (無ければ) 登録して、そのクラスの子を作り始める。以後は手続き [`listview_proc`] がメッセージに答える @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスを登録した後で作れない
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12]) -> Result<Reply, End>)]
pub(crate) fn create_window(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    let (atom, _) = super::super::control::ensure_class(ctx, super::super::control::SystemClass::ListView)?;
    super::super::child::create_of(ctx, super::super::Encoding::Ansi, args, Some(atom))
}

/// 一覧 `hwnd` の状態。
fn state_of(user: &mut User, hwnd: Hwnd) -> Result<&mut ListView, End> {
    match user.inherited.get_mut(&hwnd) {
        Some(Inherited::List(list)) => Ok(list),
        Some(Inherited::Tab(_) | Inherited::Combo(_)) | None => Err(unsupported(API, User32Case::DerivedControlState)),
    }
}

/// 親へ WM_NOTIFY を送る段。
const fn notify(list: &ListView, hwnd: Hwnd, note: Note, check: Check) -> Step {
    Step::Send(Send { hwnd: Hwnd(list.parent), message: WM_NOTIFY, wparam: Param::Value(list.id), lparam: Param::ListNote { list: hwnd, note }, check })
}

/// 答えを待つ段。
const fn then(list: Hwnd, act: Act) -> Step {
    Step::List { list, act, answer: 0 }
}

/// 状態を変える段。
const fn commit(list: Hwnd, apply: Change, told: Change) -> Step {
    then(list, Act::Commit { apply, told })
}

/// NMLISTVIEW の中身。
///
/// # 契約
/// - 拒む: 一覧の無いウィンドウなら `End`
/// - 後: 知らせ `note` の欄。利用者の値は項目のもの (LVN_INSERTITEM と LVN_DELETEALLITEMS は 0) @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn note_bytes(user: &User, hwnd: Hwnd, note: Note) -> Result<Vec<u8>, End> {
    let Some(Inherited::List(list)) = user.inherited.get(&hwnd) else {
        return Err(unsupported(API, User32Case::DerivedControlState));
    };
    match note {
        Note::Key(vk) => {
            // NMLVKEYDOWN は詰めた形で、仮想キー (2 バイト) の後の flags は 0。
            let mut block = le_bytes(&[hwnd.0, list.id, LVN_KEYDOWN]);
            block.extend(vk.to_le_bytes().into_iter().take(2));
            block.extend_from_slice(&[0; 4]);
            return Ok(block);
        }
        Note::Return => return Ok(le_bytes(&[hwnd.0, list.id, NM_RETURN])),
        Note::Plain(code) => return Ok(le_bytes(&[hwnd.0, list.id, code])),
        // 実機の uNewState・uOldState・lParam は定まらない値で、ここでは 0。
        Note::Clicked { code, item, subitem, x, y, flags } => {
            let [subitem, x, y] = [subitem, x, y].map(|value| i32::from(value).cast_unsigned());
            return Ok(le_bytes(&[hwnd.0, list.id, code, item, subitem, 0, 0, 0, x, y, 0, flags]));
        }
        Note::Activate(held) => {
            // 実機の uNewState・uOldState・lParam は定まらない値で、ここでは 0。ptAction はキーなら (-1, -1)。
            let focused = model::next(&list.states(), None, model::FOCUSED).absent(Absent::NotFound, NONE);
            let flags = mouse::key_flags(held);
            return Ok(le_bytes(&[hwnd.0, list.id, LVN_ITEMACTIVATE, focused, 0, 0, 0, 0, NONE, NONE, 0, flags]));
        }
        Note::Changing(_) | Note::Changed { .. } | Note::Edited { .. } | Note::Inserted(_) | Note::Deleting(_) | Note::DeletingAll => {}
    }
    let param = |item| list.row(item).map(|row| row.param).ok_or(sake::win::state("知らせる項目が無い"));
    let (code, item, new, old, changed, param) = match note {
        Note::Changing(change) => {
            let held = list.row(change.item).map(|row| row.state).ok_or(sake::win::state("知らせる項目が無い"))?;
            (LVN_ITEMCHANGING, change.item, change.bits, change.current(held), LVIF_STATE, param(change.item)?)
        }
        Note::Changed { change, was } => (LVN_ITEMCHANGED, change.item, change.bits, was, LVIF_STATE, param(change.item)?),
        Note::Edited { item, after, changed } => (if after { LVN_ITEMCHANGED } else { LVN_ITEMCHANGING }, item, 0, 0, changed, param(item)?),
        Note::Inserted(item) => (LVN_INSERTITEM, item, 0, 0, 0, 0),
        Note::Deleting(item) => (LVN_DELETEITEM, item, 0, 0, 0, param(item)?),
        Note::DeletingAll => (LVN_DELETEALLITEMS, NONE, 0, 0, 0, 0),
        Note::Key(_) | Note::Return | Note::Activate(_) | Note::Plain(_) | Note::Clicked { .. } => return Err(sake::win::state("キーの知らせは NMLISTVIEW でない")),
    };
    Ok(le_bytes(&[hwnd.0, list.id, code, item, 0, new, old, changed, 0, 0, param]))
}

/// NMLVDISPINFOA の中身。
///
/// # 契約
/// - 拒む: 一覧の無いウィンドウか、項目が無ければ `End`
/// - 後: 文字を問う欄と呼び出し側の入れ物 @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn ask_bytes(user: &User, hwnd: Hwnd, ask: Ask) -> Result<Vec<u8>, End> {
    let Some(Inherited::List(list)) = user.inherited.get(&hwnd) else {
        return Err(unsupported(API, User32Case::DerivedControlState));
    };
    let row = list.row(ask.item).ok_or(sake::win::state("問う項目が無い"))?;
    let mut words = vec![hwnd.0, list.id, LVN_GETDISPINFOA, LVIF_TEXT, ask.item, ask.subitem, 0, 0, ask.buffer, ask.room, 0, row.param];
    words.extend_from_slice(&[0; ITEM_REST]);
    Ok(le_bytes(&words))
}

/// NMLVDISPINFOA の手続きが戻った中身の pszText。
///
/// # 契約
/// - 拒む: 中身が短いか、親が項目に覚えさせる LVIF_DI_SETITEM を立てたか、pszText が 0 なら `None`
/// - 後: 親の答えた文字の番地 @test(sake::guests listview::the_default_host_matches_windows)
pub(crate) fn answered(block: &[u8]) -> Option<u32> {
    /// LVIF_DI_SETITEM。
    const KEEP: u32 = 0x1000;
    let word = |index: usize| block.as_chunks::<4>().0.get(index).map(|&bytes| u32::from_le_bytes(bytes));
    (word(3)? & KEEP == 0).then(|| word(8)).flatten().filter(|&text| text != 0)
}

/// 親に尋ねながら組を順に行う段。
fn starts(hwnd: Hwnd, plans: Vec<Plan>) -> Vec<Step> {
    plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: false })).collect()
}

/// 見えている行。`height` はクライアントの高さ。
fn viewed(list: &ListView, height: u32) -> View {
    View::of(list.top.absent(Absent::Unset, 0), Height(height), RowHeight(list.line))
}

/// 一覧のフォント。WM_SETFONT の無い一覧は Segoe UI 9 ポイントで描く (guest/listfont.golden の default)。
fn font_of(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Hgdi, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.font != 0 {
        return Ok(Hgdi(list.font));
    }
    if list.own_font != 0 {
        return Ok(Hgdi(list.own_font));
    }
    let code_page = ctx.core().code_page;
    let font = ctx.under_mut().message_font(DEFAULT_HEIGHT, code_page).ok_or(End::Limit(kome::Resource::Objects))?;
    state_of(ctx.dll_mut(), hwnd)?.own_font = font.0;
    Ok(font)
}

/// 一覧のフォントでの文字列 `bytes` の幅と tmHeight。
fn measure(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bytes: &[u8]) -> Result<(i32, i32), End> {
    let font = font_of(ctx, hwnd)?;
    crate::msgbox::measured(ctx, font, |ctx, dc| crate::needs::text_extent(ctx, API, dc.0, bytes))
}

/// 一覧のクライアントの高さ。
fn height_of(user: &User, hwnd: Hwnd) -> Result<u32, End> {
    let window = user.window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?;
    Ok(window.client().size().1)
}

/// LVN_KEYDOWN の答えを受けた後の段。親が 0 でない値を返せば何もしない。
fn pressed_key(list: &mut ListView, hwnd: Hwnd, (vk, held): (u32, Held), (answer, height): (u32, u32)) -> Result<Vec<Step>, End> {
    Ok(if answer != 0 {
        Vec::new()
    } else if vk == VK_RETURN && !list.rows.is_empty() {
        vec![notify(list, hwnd, Note::Return, Check::Nothing), notify(list, hwnd, Note::Activate(held), Check::Nothing)]
    } else if let Some(key) = Key::of(vk) {
        let view = viewed(list, height);
        let states = list.states();
        let pressed = keys::press(Listing { states: &states, mark: list.mark, single: list.single, view }, key, held);
        steps_of(list, hwnd, pressed)
    } else {
        Vec::new()
    })
}

/// LVM_ENSUREVISIBLE。無い項目は FALSE。一部だけ見える行を許す指定は、レポート表示では効かない。
fn ensure_visible(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32) -> Result<Reply, End> {
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.row(item).is_none() {
        return Ok(Reply::Return(0));
    }
    list.top = Some(viewed(list, height).shown(item));
    Ok(Reply::Return(TRUE))
}

/// 最初の列の項目 `item` の文字の矩形の元。親に問う文字の項目と列の無い一覧は測っていない。
fn label_of(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32) -> Result<Label, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let column = list.columns.first().map(|column| column.width).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let text = list.row(item).and_then(|row| row.cell(0).cloned()).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let (width, _) = measure(ctx, hwnd, &text)?;
    Ok(Label { text: width, column })
}

/// LVM_GETITEMRECT。無い項目の答えは測っていない。
fn item_rect(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, rect: u32) -> Result<Reply, End> {
    let Ok([code, ..]) = ctx.read_or_raise::<[u32; 4]>(Va::new(rect))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.row(item).is_none() || list.columns.is_empty() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let mut widths = Vec::new();
    for column in &list.columns {
        widths.push(Width(column.width));
    }
    let [left, top, right, bottom] = viewed(list, height).bounds(item, &widths);
    let words = match code {
        LVIR_BOUNDS => [left, top, right, bottom],
        LVIR_ICON => [label::LEFT, top, label::LEFT, bottom],
        LVIR_LABEL => [label::LEFT, top, list.columns.first().map(|column| column.width).ok_or(unsupported(API, User32Case::ListItemForm))?, bottom],
        LVIR_SELECTBOUNDS => [label::LEFT, top, label_of(ctx, hwnd, item)?.right(), bottom],
        _ => return Err(unsupported(API, User32Case::ListItemForm)),
    };
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(TRUE))
}

/// LVM_HITTEST: 点が項目の文字の上なら LVHT_ONITEMLABEL と項目、他は LVHT_NOWHERE と -1。副項目は書かない。
fn hit_test(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, info: u32) -> Result<Reply, End> {
    let Ok([x, y, _, _]) = ctx.read_or_raise::<[u32; 4]>(Va::new(info))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let item = hit_item(ctx, hwnd, (x.cast_signed(), y.cast_signed()))?;
    let flags = if item.is_some() { LVHT_ONITEMLABEL } else { LVHT_NOWHERE };
    let found = item.absent(Absent::NotFound, NONE);
    let mut bytes = Vec::new();
    for word in [x, y, flags, found] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(info), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(found))
}

/// クライアントの点 `at` に文字のある項目。
fn hit_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (x, y): (i32, i32)) -> Result<Option<u32>, End> {
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(item) = viewed(list, height).item_at(y, list.count()?) else {
        return Ok(None);
    };
    Ok(label_of(ctx, hwnd, item)?.hit(x).then_some(item))
}

/// LVM_GETSTRINGWIDTHA: 一覧のフォントでの文字列の幅。
fn string_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, text: u32) -> Result<Reply, End> {
    let Ok(bytes) = text_at(ctx, API, text)? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let (width, _) = measure(ctx, hwnd, &bytes)?;
    Ok(Reply::Return(width.cast_unsigned()))
}

/// WM_SETFONT: フォントを覚えて、行の高さを測り直す。0 は既定のフォント。
fn set_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<Reply, End> {
    state_of(ctx.dll_mut(), hwnd)?.font = font;
    let line = if font == 0 { RowHeight::DEFAULT } else { RowHeight::of_text(measure(ctx, hwnd, &[])?.1) };
    state_of(ctx.dll_mut(), hwnd)?.line = line.0;
    Ok(Reply::Return(0))
}

/// フォーカスを外す CHANGING の答えを受けた後の段。親が拒めば移らない。
fn unfocused(hwnd: Hwnd, change: Change, follow: Follow, answer: u32) -> Vec<Step> {
    if answer != 0 {
        return Vec::new();
    }
    let mut steps = vec![commit(hwnd, change, change)];
    for phase in keys::released(follow) {
        steps.push(step_of(hwnd, phase));
    }
    steps
}

/// 起点を覚えて、キーの手順の段を作る。
fn steps_of(list: &mut ListView, hwnd: Hwnd, pressed: Pressed) -> Vec<Step> {
    list.mark = pressed.mark;
    let show = pressed.show.map(|item| then(hwnd, Act::Show(item)));
    pressed.phases.into_iter().map(|phase| step_of(hwnd, phase)).chain(show).collect()
}

/// 押されている Shift と Ctrl (呼び出したスレッドのキーの状態)。
fn held(ctx: &Ctx<'_, '_, User>) -> Held {
    let thread = ctx.at().thread;
    let down = |vk| ctx.dll().queues.get(&thread).is_some_and(|queue| queue.keys.key_state(Vk(vk)) & 0x8000 != 0);
    Held { shift: down(0x10), control: down(0x11) }
}

/// WM_KEYDOWN: 親に LVN_KEYDOWN を送ってから、キーの動きをする。
fn key_down(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, vk: u32) -> Result<Reply, End> {
    let held = held(ctx);
    let list = state_of(ctx.dll_mut(), hwnd)?;
    list.swallow = list.swallow.pressed(vk, held);
    let steps = vec![notify(list, hwnd, Note::Key(vk), Check::Answer), then(hwnd, Act::Pressed { vk, held })];
    seq::answering(ctx, steps, 0)
}

/// WM_CHAR: Ctrl と空白の後は文字を受け流して TRUE。他は、空白がフォーカスのある項目を選び、他の制御の文字は何もしない。
/// 文字で項目を探す入力は測っていない。
fn typed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, character: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if let Some(left) = list.swallow.taken() {
        list.swallow = left;
        return Ok(Reply::Return(TRUE));
    }
    if character > u32::from(b' ') {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    if character != u32::from(b' ') {
        return Ok(Reply::Return(0));
    }
    let control = held(ctx).control;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let states = list.states();
    let pressed = keys::typed_space(Listing { states: &states, mark: list.mark, single: list.single, view: View::default() }, control);
    let steps = steps_of(list, hwnd, pressed);
    seq::answering(ctx, steps, 0)
}

/// キーの手順の段。
const fn step_of(hwnd: Hwnd, phase: Phase) -> Step {
    match phase {
        Phase::Change(target) => then(hwnd, Act::Start { plan: Plan { target, release: None }, counts: false }),
        Phase::Clear => then(hwnd, Act::Clear),
        Phase::Release { item, then: follow } => then(hwnd, Act::Release { item, then: follow }),
        Phase::Follow(follow) => then(hwnd, Act::Follow(follow)),
    }
}

/// LVITEMA を読む。
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<[u32; _], Reply>, End>)]
fn read_item(ctx: &mut Ctx<'_, '_, User>, addr: u32) -> Result<Result<[u32; ITEM_WORDS], Reply>, End> {
    ctx.read_or_raise::<[u32; ITEM_WORDS]>(Va::new(addr))
}

/// 捕まえを失った一覧へ送る WM_CAPTURECHANGED。
const fn uncaptured(hwnd: Hwnd) -> Step {
    Step::Send(Send::values(hwnd, Words { message: WM_CAPTURECHANGED, wparam: 0, lparam: 0 }))
}

/// ボタンを押すメッセージ: 押した所の手順を行い、要るなら離れるのを待つ。
fn button_down(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, (wparam, lparam): (u32, u32)) -> Result<Reply, End> {
    if state_of(ctx.dll_mut(), hwnd)?.pressing.is_some() {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    let at = mouse::position(lparam);
    let mouse = Mouse {
        x: at.x,
        y: at.y,
        right: matches!(message, WM_RBUTTONDOWN | WM_RBUTTONDBLCLK),
        double: matches!(message, WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK),
        held: mouse::keys_held(wparam),
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![then(hwnd, Act::Grab(mouse))], Done::Press(hwnd))
}

/// 押した所の手順と、離れた後の段。
fn clicked(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, mouse: Mouse) -> Result<Vec<Step>, End> {
    let Mouse { x: at_x, y: at_y, right, double, held } = mouse;
    let (x, y) = (i32::from(at_x), i32::from(at_y));
    let refused = || unsupported(API, User32Case::ListItemForm);
    let item = hit_item(ctx, hwnd, (x, y))?;
    let thread = ctx.at().thread;
    let focused = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(hwnd);
    let height = height_of(ctx.dll(), hwnd)?;
    let corner = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client();
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let view = viewed(list, height);
    // 下の端で一部だけ見える行を押したときに先頭の行が動くかは測っていない。
    if item.is_some_and(|at| mouse::partly_seen(at, view)) {
        return Err(refused());
    }
    let states = list.states();
    let button = if right { Button::Right } else { Button::Left };
    let found = mouse::click(Listing { states: &states, mark: list.mark, single: list.single, view }, Clicked { item, button, double, held, focused }).ok_or_else(refused)?;
    list.mark = found.mark;
    let (index, subitem) = if let Some(index) = item {
        (index, 0)
    } else {
        let mut widths = Vec::new();
        for column in &list.columns {
            widths.push(Width(column.width));
        }
        (NONE, i16::try_from(label::missed(x, &widths).ok_or_else(refused)?).map_err(|_| refused())?)
    };
    let flags = mouse::key_flags(held);
    let mut tail = Vec::new();
    for phase in found.after {
        tail.push(step_of(hwnd, phase));
    }
    if let Some(old) = found.settle {
        tail.push(then(hwnd, Act::Settle(old)));
    }
    if found.focus == Focusing::After {
        tail.push(then(hwnd, Act::TakeFocus));
    }
    let screen = mouse::on_screen(Point { x: corner.left, y: corner.top }, Point { x: at_x, y: at_y });
    if found.tells {
        let code = match (right, double) {
            (false, false) => NM_CLICK,
            (false, true) => NM_DBLCLK,
            (true, false) => NM_RCLICK,
            (true, true) => NM_RDBLCLK,
        };
        let note = Note::Clicked { code, item: index, subitem, x: at_x, y: at_y, flags };
        let menu = right && !double;
        tail.push(notify(list, hwnd, note, if menu { Check::Answer } else { Check::Nothing }));
        if menu {
            tail.push(then(hwnd, Act::Context { x: screen.x, y: screen.y }));
        }
        if double && !right && item.is_some() {
            tail.push(notify(list, hwnd, Note::Clicked { code: LVN_ITEMACTIVATE, item: index, subitem, x: at_x, y: at_y, flags }, Check::Nothing));
        }
    }
    let mut steps = Vec::new();
    if found.focus == Focusing::Before {
        steps.push(then(hwnd, Act::TakeFocus));
    }
    for phase in found.before {
        steps.push(step_of(hwnd, phase));
    }
    if found.waits {
        list.pressing = Some(Pressing { x: screen.x, y: screen.y, rest: tail });
        steps.push(then(hwnd, Act::Capture));
    } else {
        steps.append(&mut tail);
    }
    Ok(steps)
}

/// SetFocus(一覧) の段。活性でない隠れたウィンドウの中の一覧は、先にそのウィンドウを活性にする。
fn take_focus(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let thread = ctx.at().thread;
    if ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(hwnd) {
        return Ok(Vec::new());
    }
    let (top, disabled) = crate::family::ascend(ctx.dll(), hwnd, |_, window| window.style & crate::family::WS_DISABLED != 0);
    if disabled {
        return Err(unsupported(API, User32Case::FocusDisabled));
    }
    let mut steps = if ctx.dll().desktop.activation.active() == Some(top) { Vec::new() } else { crate::input::focus::activation(ctx, top, None)? };
    steps.push(Step::Focus(hwnd));
    Ok(steps)
}

/// ボタンが離れるのを待つ一覧の、取り出しへ進む。待つものが無ければ 0。
///
/// # 契約
/// - 拒む: 取り出しの拒むもの
/// - 後: 待つ押し方があれば取り出し、無ければ 0 を返す @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn awaiting(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let waits = matches!(ctx.dll().inherited.get(&hwnd), Some(Inherited::List(list)) if list.pressing.is_some());
    if !waits {
        return Ok(Reply::Return(0));
    }
    let filter = Filter { target: Wanting::Any, range: None };
    crate::retrieve::retrieve_with(ctx, thread, Retrieve::new(Out::Press(hwnd), filter, How::Get))
}

/// ボタンが離れるのを待つ間に取り出した `message`。
///
/// # 契約
/// - 拒む: 捕まえを失う、押した所からの移動 (ドラッグ)、他のボタン、Esc
/// - 後: 左か右のボタンが離れれば捕まえを放して残りの段を行い 0、他は宛先へ配って待ち続ける @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    if !matches!(ctx.dll().inherited.get(&hwnd), Some(Inherited::List(list)) if list.pressing.is_some()) {
        return Ok(Reply::Return(0));
    }
    if ctx.dll().desktop.capture != Some(hwnd) {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(pressing) = list.pressing.as_ref() else {
        return Ok(Reply::Return(0));
    };
    // 待つボタンでなくても、離れたメッセージで輪は終わり、そのメッセージは配らない。
    if message.hwnd == hwnd.0 && matches!(message.message, WM_LBUTTONUP | WM_RBUTTONUP) {
        let Some(mut pressing) = list.pressing.take() else {
            return Ok(Reply::Return(0));
        };
        let mut steps = vec![then(hwnd, Act::Uncapture)];
        steps.append(&mut pressing.rest);
        return seq::run(ctx, thread, steps, Done::Value(0));
    }
    let moved = message.message == WM_MOUSEMOVE && (message.pt.x, message.pt.y) != (pressing.x, pressing.y);
    let pressed = (WM_LBUTTONDOWN..=WM_MBUTTONDBLCLK).contains(&message.message);
    let escaped = message.message == WM_KEYDOWN && message.wparam == VK_ESCAPE;
    if moved || pressed || escaped {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    if message.message == WM_MOUSEMOVE {
        return awaiting(ctx, thread, hwnd);
    }
    match crate::msg::dispatch(ctx, message, Dispatcher::Press(hwnd))? {
        Reply::Return(_) => awaiting(ctx, thread, hwnd),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
    }
}

/// SysListView32 の手続き (sakeuser32.dll の ListViewProc)。
///
/// # 契約
/// - 拒む: [`holder`] の拒むウィンドウ、測っていないメッセージ、測った形でない欄か位置なら `End`
/// - 後: 作成・枠・位置のメッセージは DefWindowProcA と同じ (WM_CREATE は [`create`])、LVM_* は上の決まりの答えと親への知らせ @test(sake::guests listview::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn listview_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let holder = holder(ctx.dll(), API, hwnd.0)?;
    if holder.visible {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    match message.0 {
        WM_NCCREATE | WM_NCCALCSIZE | WM_STYLECHANGING | WM_STYLECHANGED | WM_MOVE | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_SHOWWINDOW | WM_PARENTNOTIFY | WM_UAHDESTROYWINDOW => {
            def_window_proc_a(ctx, (hwnd, message, wparam, lparam))
        }
        WM_CREATE => create(ctx, holder),
        WM_DESTROY => {
            let steps = vec![then(hwnd, Act::DeleteAll)];
            seq::answering(ctx, steps, 0)
        }
        WM_NCDESTROY => {
            let own = state_of(ctx.dll_mut(), hwnd)?.own_font;
            if own != 0 {
                crate::needs::delete_font(ctx, Hgdi(own));
            }
            ctx.dll_mut().inherited.remove(&holder.hwnd);
            Ok(Reply::Return(0))
        }
        WM_SIZE | WM_KEYUP | WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_CAPTURECHANGED => Ok(Reply::Return(0)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => button_down(ctx, hwnd, message.0, (wparam.0, lparam.0)),
        WM_SETFOCUS | WM_KILLFOCUS => {
            let code = if message.0 == WM_SETFOCUS { NM_SETFOCUS } else { NM_KILLFOCUS };
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let steps = vec![notify(list, hwnd, Note::Plain(code), Check::Nothing)];
            seq::answering(ctx, steps, 0)
        }
        WM_CONTEXTMENU | WM_IME_SETCONTEXT | WM_IME_NOTIFY => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        WM_SETFONT => set_font(ctx, hwnd, wparam.0),
        WM_GETFONT => Ok(Reply::Return(font_of(ctx, hwnd)?.0)),
        LVM_GETITEMCOUNT => Ok(Reply::Return(state_of(ctx.dll_mut(), hwnd)?.count()?)),
        LVM_GETSELECTEDCOUNT => {
            let states = state_of(ctx.dll_mut(), hwnd)?.states();
            Ok(Reply::Return(model::count(&states, model::SELECTED).ok_or(sake::win::state("一覧の項目の数が 32 ビットを超えた"))?))
        }
        LVM_GETNEXTITEM => {
            let flags = lparam.0;
            if !model::held(flags) {
                return Err(unsupported(API, User32Case::ListItemForm));
            }
            let states = state_of(ctx.dll_mut(), hwnd)?.states();
            let after = (wparam.0 != NONE).then_some(wparam.0);
            Ok(Reply::Return(model::next(&states, after, flags).absent(Absent::NotFound, NONE)))
        }
        LVM_GETITEMSTATE => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            Ok(Reply::Return(list.row(wparam.0).map(|row| model::Mask(lparam.0).of(row.state)).absent(Absent::NotFound, 0)))
        }
        LVM_SETITEMSTATE => set_state(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETTOPINDEX | LVM_GETCOUNTPERPAGE => {
            let height = height_of(ctx.dll(), hwnd)?;
            let view = viewed(state_of(ctx.dll_mut(), hwnd)?, height);
            Ok(Reply::Return(if message.0 == LVM_GETTOPINDEX { view.top } else { view.page }))
        }
        LVM_ENSUREVISIBLE => ensure_visible(ctx, hwnd, wparam.0),
        LVM_GETITEMRECT => item_rect(ctx, hwnd, wparam.0, lparam.0),
        LVM_HITTEST => hit_test(ctx, hwnd, lparam.0),
        LVM_GETSTRINGWIDTHA => string_width(ctx, hwnd, lparam.0),
        LVM_GETSELECTIONMARK => Ok(Reply::Return(state_of(ctx.dll_mut(), hwnd)?.mark.absent(Absent::NotFound, NONE))),
        LVM_SETSELECTIONMARK => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let old = list.mark.absent(Absent::NotFound, NONE);
            // 範囲の外の番号では起点を替えない。
            if lparam.0 == NONE {
                list.mark = None;
            } else if list.row(lparam.0).is_some() {
                list.mark = Some(lparam.0);
            }
            Ok(Reply::Return(old))
        }
        WM_GETDLGCODE => Ok(Reply::Return(DLGC_WANTS)),
        WM_KEYDOWN => key_down(ctx, hwnd, wparam.0),
        WM_CHAR => typed(ctx, hwnd, wparam.0),
        LVM_GETCOLUMNWIDTH => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let column = list.columns.get(sake::guest::host_len(wparam.0)).or_else(|| list.columns.last()).ok_or(unsupported(API, User32Case::ListItemForm))?;
            Ok(Reply::Return(column.width))
        }
        LVM_INSERTCOLUMNA => insert_column(ctx, hwnd, wparam.0, lparam.0),
        LVM_INSERTITEMA => insert(ctx, hwnd, lparam.0),
        LVM_SETITEMA => set_item(ctx, hwnd, lparam.0),
        LVM_SETITEMTEXTA => set_text(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETITEMTEXTA => get_text(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETITEMA => get_item(ctx, hwnd, lparam.0),
        LVM_DELETEITEM => delete(ctx, hwnd, wparam.0),
        LVM_DELETEALLITEMS => seq::answering(ctx, vec![then(hwnd, Act::DeleteAll)], TRUE),
        _ if application(message.0) => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// WM_CREATE: 状態を作り、親に知らせの形式を問う。
///
/// # 契約
/// - 拒む: レポート表示の他の測っていない様式なら `End`
/// - 後: 列も項目も無い状態を覚え、WM_NOTIFYFORMAT を問うて 0 @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を覚えた後で止まる
fn create(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Reply, End> {
    let Holder { hwnd, parent, style, visible: _ } = holder;
    let split = model::style(style);
    if !super::measured_style(split.rest, LVS_REPORT) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("作るウィンドウが無い"))?;
    let id = super::super::family::menu_field(window.family, None);
    let list = ListView { single: split.single, id, parent: parent.0, top: Some(0), line: RowHeight::DEFAULT.0, ..ListView::default() };
    ctx.dll_mut().inherited.insert(hwnd, Inherited::List(list));
    let ask = Step::Send(Send { hwnd: parent, message: WM_NOTIFYFORMAT, wparam: Param::Value(hwnd.0), lparam: Param::Value(NF_QUERY), check: Check::Equals(NFR_ANSI) });
    let state = Step::Send(Send { hwnd: parent, message: WM_QUERYUISTATE, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Equals(0) });
    seq::answering(ctx, vec![ask, state, Step::Succeed], 0)
}

/// LVM_SETITEMSTATE。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
fn set_state(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, lparam: u32) -> Result<Reply, End> {
    let [_, _, _, bits, mask, _, _, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let wanted = Wanted { mask, bits };
    if !wanted.held() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let states = list.states();
    let target = if index == NONE { Target::All } else if list.row(index).is_some() { Target::One(index) } else { return Ok(Reply::Return(0)) };
    let plans = model::set_state(&states, target, wanted, list.single).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let nothing = list.single && index == NONE && wanted.selects();
    // 呼び出しが FALSE になるのは、相手の項目の変更を親が拒んだときだけ。他の項目の選びを外すのを拒んでも、全ての項目の変更の
    // 一つを拒んでも TRUE。
    let steps = plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: target == Target::One(plan.target.item) })).collect();
    seq::answering(ctx, steps, if nothing { 0 } else { TRUE })
}

/// LVM_INSERTCOLUMNA: 列を足す。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
fn insert_column(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, lparam: u32) -> Result<Reply, End> {
    let [mask, format, width, text] = match ctx.read_or_raise::<[u32; 4]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask != LVCF_MEASURED {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let text = match text_at(ctx, API, text)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let at = sake::guest::host_len(index).min(list.columns.len());
    // 項目のある一覧の途中に列を足すと副項目の文字がずれるが、その並びは Windows で測っていない。
    if at < list.columns.len() && !list.rows.is_empty() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    list.columns.insert(at, Column { text, width, format });
    Ok(Reply::Return(u32::try_from(at).map_err(|_| sake::win::state("列の番号が 32 ビットを超えた"))?))
}

/// ゲストの項目の文字 (LPSTR_TEXTCALLBACK は持たない)。
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<Option<Vec<u8>>, Reply>, End>)]
fn cell_at(ctx: &mut Ctx<'_, '_, User>, addr: u32) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    if addr == CALLBACK {
        return Ok(Ok(None));
    }
    Ok(text_at(ctx, API, addr)?.map(Some))
}

/// LVM_INSERTITEMA: 項目を足し、状態を持たせるなら知らせてから LVN_INSERTITEM を送る。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn insert(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let [mask, item, subitem, bits, state_mask, text, _, _, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask & LVIF_TEXT == 0 || mask & !(LVIF_TEXT | LVIF_PARAM | LVIF_STATE) != 0 || subitem != 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let cell = match cell_at(ctx, text)? {
        Ok(cell) => cell,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let at = sake::guest::host_len(item).min(list.rows.len());
    let item = u32::try_from(at).map_err(|_| sake::win::state("項目の番号が 32 ビットを超えた"))?;
    let param = if mask & LVIF_PARAM != 0 { param } else { 0 };
    list.rows.insert(at, Row { cells: vec![cell], state: 0, param });
    list.mark = model::mark_inserted(list.mark, item);
    let mut steps = Vec::new();
    if mask & LVIF_STATE != 0 && model::Mask(state_mask).of(bits) != 0 {
        let wanted = Wanted { mask: state_mask, bits };
        if !wanted.held() {
            return Err(unsupported(API, User32Case::ListItemForm));
        }
        let plans = model::inserted(&list.states(), item, wanted, list.single).ok_or(unsupported(API, User32Case::ListItemForm))?;
        steps.extend(plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: false })));
    }
    steps.push(then(hwnd, Act::Inserted(item)));
    seq::answering(ctx, steps, item)
}

/// LVM_SETITEMA: 項目か副項目の文字と、項目の利用者の値を替える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn set_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let [mask, item, subitem, _, _, text, _, _, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask == 0 || mask & !(LVIF_TEXT | LVIF_PARAM) != 0 || (subitem != 0 && mask != LVIF_TEXT) {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    edit(ctx, hwnd, Act::Edit { item, mask, subitem, text, param })
}

/// LVM_SETITEMTEXTA: LVITEMA の副項目と文字で、番号 `item` の項目の文字を替える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
fn set_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, lparam: u32) -> Result<Reply, End> {
    let [_, _, subitem, _, _, text, _, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    edit(ctx, hwnd, Act::Edit { item, mask: LVIF_TEXT, subitem, text, param: 0 })
}

/// 文字か利用者の値を替える。項目そのもの (副項目 0) は親に CHANGING を問うてから。無い項目と列は FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Act) -> Result<Reply, End>)]
fn edit(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, act: Act) -> Result<Reply, End> {
    let Act::Edit { item, mask, subitem, .. } = act else {
        return Err(sake::win::state("替える段でない"));
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.row(item).is_none() || (subitem != 0 && sake::guest::host_len(subitem) >= list.columns.len()) {
        return Ok(Reply::Return(0));
    }
    let steps = if subitem == 0 {
        vec![notify(list, hwnd, Note::Edited { item, after: false, changed: mask }, Check::Answer), then(hwnd, act)]
    } else {
        vec![then(hwnd, act)]
    };
    seq::answering(ctx, steps, TRUE)
}

/// LVM_GETITEMTEXTA: 副項目の文字を入れ物に写し、長さを答える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
fn get_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, lparam: u32) -> Result<Reply, End> {
    let [_, _, subitem, _, _, buffer, room, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    fetch(ctx, hwnd, Ask { item, subitem, buffer, room }, true)
}

/// 項目の文字を入れ物に写す。持たない文字は親に問う。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Ask, bool) -> Result<Reply, End>)]
fn fetch(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, ask: Ask, length: bool) -> Result<Reply, End> {
    let Ask { item, subitem, buffer, room } = ask;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let row = list.row(item).ok_or(unsupported(API, User32Case::ListItemForm))?;
    // 列の無い副項目も親に問う。
    if room == 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    if let Some(text) = row.cell(subitem).cloned() {
        let copied = copy(ctx, &text, buffer, room)?;
        return Ok(Reply::Return(if length { copied } else { TRUE }));
    }
    let send = Step::Send(Send { hwnd: Hwnd(list.parent), message: WM_NOTIFY, wparam: Param::Value(list.id), lparam: Param::ListAsk { list: hwnd, ask }, check: Check::ListText });
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &[0]).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    seq::answering(ctx, vec![send, then(hwnd, Act::Copy { buffer, room, length })], 0)
}

/// `text` を `room` バイトの入れ物 `buffer` に写し、写した長さを返す。
#[flux_rs::spec(fn(&mut Ctx<User>, &[u8], u32, u32) -> Result<u32, End>)]
fn copy(ctx: &mut Ctx<'_, '_, User>, text: &[u8], buffer: u32, room: u32) -> Result<u32, End> {
    let bytes = cut(text, sake::guest::host_len(room)).ok_or(unsupported(API, User32Case::ListItemForm))?;
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    let length = bytes.iter().take_while(|&&byte| byte != 0).count();
    u32::try_from(length).map_err(|_| sake::win::state("文字の長さが 32 ビットを超えた"))
}

/// LVM_GETITEMA: 求めた欄を LVITEMA に書く。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn get_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let [mask, item, subitem, state, state_mask, buffer, room, image, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask & !(LVIF_TEXT | LVIF_PARAM | LVIF_STATE) != 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let Some(row) = state_of(ctx.dll_mut(), hwnd)?.row(item) else {
        return Ok(Reply::Return(0));
    };
    let state = if mask & LVIF_STATE != 0 { model::Mask(state_mask).of(row.state) } else { state };
    let param = if mask & LVIF_PARAM != 0 { row.param } else { param };
    let bytes = le_bytes(&[mask, item, subitem, state, state_mask, buffer, room, image, param]);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(lparam), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    if mask & LVIF_TEXT == 0 {
        return Ok(Reply::Return(TRUE));
    }
    fetch(ctx, hwnd, Ask { item, subitem, buffer, room }, false)
}

/// LVM_DELETEITEM。無い項目は FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
fn delete(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(plans) = model::delete(&list.states(), item) else {
        return Ok(Reply::Return(0));
    };
    let mut steps: Vec<Step> = plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: false })).collect();
    steps.push(notify(list, hwnd, Note::Deleting(item), Check::Nothing));
    steps.push(then(hwnd, Act::Remove(item)));
    seq::answering(ctx, steps, TRUE)
}

/// 親の答え `answer` を受けて段 `act` を行い、続きの段を返す。
///
/// # 契約
/// - 拒む: 一覧が無いか、ゲストのメモリを読み書きできなければ `End`
/// - 後: 状態を変えて、続きの知らせの段 @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を変えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Act, u32) -> Result<Vec<Step>, End>)]
pub(crate) fn act(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, act: Act, answer: u32) -> Result<Vec<Step>, End> {
    // 親が知らせの中で一覧を壊した後の段は、何もしない。
    if !ctx.dll().inherited.contains_key(&hwnd) {
        return Ok(Vec::new());
    }
    let refused = |counts: bool| if counts { vec![Step::Finish(0)] } else { Vec::new() };
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    Ok(match act {
        Act::Start { plan, counts } => match list.row(plan.target.item) {
            Some(_) => vec![notify(list, hwnd, Note::Changing(plan.target), Check::Answer), then(hwnd, Act::Asked { plan, counts })],
            None => Vec::new(),
        },
        Act::Asked { plan, counts } if answer == 0 => match plan.release {
            Some(release) => vec![notify(list, hwnd, Note::Changing(release), Check::Answer), then(hwnd, Act::Released { plan, counts })],
            None => vec![commit(hwnd, plan.target, plan.target)],
        },
        Act::Released { plan, .. } if answer == 0 => {
            let release = plan.release.map(|release| commit(hwnd, release, release));
            release.into_iter().chain([commit(hwnd, plan.target, plan.target)]).collect()
        }
        // 親がフォーカスを手放すのを拒んだら、相手の他の欄だけを変える。
        Act::Released { plan, .. } => vec![commit(hwnd, plan.target.without_focus(), plan.target)],
        Act::Asked { counts, .. } => refused(counts),
        Act::Commit { apply, told } => {
            let Some(row) = list.row_mut(apply.item) else { return Ok(Vec::new()) };
            let (was, now) = (told.current(row.state), apply.applied(row.state));
            if now == row.state {
                Vec::new()
            } else {
                row.state = now;
                // 起点の無い一覧では、フォーカスを立てた項目が起点になる。
                if apply.applied(0) & model::FOCUSED != 0 {
                    list.mark = list.mark.or(Some(apply.item));
                }
                vec![notify(list, hwnd, Note::Changed { change: told, was }, Check::Nothing)]
            }
        }
        Act::Edit { item, mask, subitem, text, param } => {
            if subitem == 0 && answer != 0 {
                return Ok(refused(true));
            }
            let cell = if mask & LVIF_TEXT != 0 {
                match cell_at(ctx, text)? {
                    Ok(cell) => Some(cell),
                    Err(_) => return Err(unsupported(API, User32Case::UnreadableWritableMemory)),
                }
            } else {
                None
            };
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let Some(row) = list.row_mut(item) else { return Ok(Vec::new()) };
            // 文字を替えた知らせはいつも LVIF_TEXT を持ち、利用者の値は違うときだけ。
            let changed = model::edited(mask, row.param != param);
            if let Some(cell) = cell {
                row.set_cell(subitem, cell);
            }
            if mask & LVIF_PARAM != 0 {
                row.param = param;
            }
            if subitem == 0 && changed != 0 { vec![notify(list, hwnd, Note::Edited { item, after: true, changed }, Check::Nothing)] } else { Vec::new() }
        }
        Act::Copy { buffer, room, length } => {
            let Ok(text) = text_at(ctx, API, answer)? else {
                return Err(unsupported(API, User32Case::UnreadableWritableMemory));
            };
            let copied = copy(ctx, &text, buffer, room)?;
            vec![Step::Finish(if length { copied } else { TRUE })]
        }
        Act::DeleteAll => vec![notify(list, hwnd, Note::DeletingAll, Check::Answer), then(hwnd, Act::Cleared)],
        Act::Cleared if answer == 0 => vec![then(hwnd, Act::DropLast)],
        Act::Cleared => {
            list.rows.clear();
            list.mark = None;
            list.top = Some(0);
            Vec::new()
        }
        Act::DropLast => {
            if let Some(last) = list.count()?.checked_sub(1) {
                vec![notify(list, hwnd, Note::Deleting(last), Check::Nothing), then(hwnd, Act::Remove(last)), then(hwnd, Act::DropLast)]
            } else {
                list.top = Some(0);
                Vec::new()
            }
        }
        Act::Remove(item) => {
            if list.row(item).is_some() {
                list.rows.remove(sake::guest::host_len(item));
                list.mark = model::mark_deleted(list.mark, model::Removed { at: item, left: list.count()? });
            }
            Vec::new()
        }
        Act::Inserted(item) => vec![notify(list, hwnd, Note::Inserted(item), Check::Nothing)],
        Act::Pressed { vk, held } => pressed_key(list, hwnd, (vk, held), (answer, height))?,
        // 親がフォーカスを手放すのを拒んで移らなかった項目は、見えるようにしない。
        Act::Show(item) => {
            if list.row(item).is_some_and(|row| row.state & model::FOCUSED != 0) {
                list.top = Some(viewed(list, height).shown(item));
            }
            Vec::new()
        }
        Act::Clear => {
            let states = list.states();
            let plans = model::set_state(&states, Target::All, Wanted { mask: model::SELECTED, bits: 0 }, list.single).ok_or(sake::win::state("一覧の選びを外せない"))?;
            starts(hwnd, plans)
        }
        Act::Release { item, then: follow } => {
            let change = Change { item, mask: model::FOCUSED, bits: 0 };
            vec![notify(list, hwnd, Note::Changing(change), Check::Answer), then(hwnd, Act::Unfocus { change, then: follow })]
        }
        Act::Unfocus { change, then: follow } => unfocused(hwnd, change, follow, answer),
        Act::Grab(mouse) => {
            ctx.dll_mut().desktop.capture = Some(hwnd);
            let (user, _, env) = ctx.parts();
            crate::input::capture::release(user, env, hwnd)?;
            let list = state_of(ctx.dll_mut(), hwnd)?;
            vec![uncaptured(hwnd), notify(list, hwnd, Note::Plain(NM_RELEASEDCAPTURE), Check::Nothing), then(hwnd, Act::Click(mouse))]
        }
        Act::Click(mouse) => clicked(ctx, hwnd, mouse)?,
        Act::Capture => {
            ctx.dll_mut().desktop.capture = Some(hwnd);
            Vec::new()
        }
        Act::Uncapture => {
            let (user, _, env) = ctx.parts();
            crate::input::capture::release(user, env, hwnd)?;
            vec![uncaptured(hwnd)]
        }
        Act::TakeFocus => take_focus(ctx, hwnd)?,
        Act::Settle(item) => {
            if list.row(item).is_some_and(|row| row.state & model::FOCUSED != 0) {
                vec![then(hwnd, Act::Start { plan: Plan { target: Change { item, mask: model::SELECTED, bits: 0 }, release: None }, counts: false })]
            } else {
                Vec::new()
            }
        }
        Act::Context { x, y } => {
            if answer == 0 {
                let packed = crate::input::point_lparam(Point { x, y });
                vec![Step::Send(Send::values(hwnd, Words { message: WM_CONTEXTMENU, wparam: hwnd.0, lparam: packed }))]
            } else {
                Vec::new()
            }
        }
        Act::Follow(follow) => {
            let states = list.states();
            let plans = keys::follow(&states, follow, list.single).ok_or(sake::win::state("移る先の項目が無い"))?;
            starts(hwnd, plans)
        }
    })
}
