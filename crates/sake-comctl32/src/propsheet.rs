//! プロパティシートの本体 (comctl32 の `PropertySheetA`)。
//!
//! シートは user32 の `DialogBoxIndirectParamA` で開くモーダルのダイアログで、手続きは comctl32 の `PropSheetDlgProc`。枠のひな形
//! ([`sake_comctl32_core::sheet::template`]) は PSCB_PRECREATE の呼び返しへ書き換えられる形で渡し、タブのコントロールは
//! WM_INITDIALOG で作る。その後、始めのページを user32 の `CreateDialogIndirectParamA` で作り、ページの大きさに合わせてシートと
//! 子を置き直して PSN_SETACTIVE を送る。順は Windows 実機 (guest/sheetinit.golden・guest/sheetpage.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::{Api, Dll, TRUE, api, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::codepage::{Length, read_bytes};
use sake::win::leaf;
use sake_comctl32_core::sheet::{layout, template};
use sake_save::Save;

use crate::cases::Comctl32Case;
use crate::sheet::{block_of, copy_of};
use crate::{Comctl32, Next};

const API: &str = "PropertySheetA";
/// PSH_USECALLBACK。
const PSH_USECALLBACK: u32 = 0x0100;
/// PSCB_INITIALIZED。
const PSCB_INITIALIZED: u32 = 1;
/// PSCB_PRECREATE。
const PSCB_PRECREATE: u32 = 2;
/// WM_INITDIALOG。
const WM_INITDIALOG: u32 = 0x0110;
/// WM_SETFONT。
const WM_SETFONT: u32 = 0x0030;
/// WM_GETFONT。
const WM_GETFONT: u32 = 0x0031;
/// WS_EX_NOPARENTNOTIFY。
const WS_EX_NOPARENTNOTIFY: u32 = 0x0004;
/// PSPCB_CREATE。
const PSPCB_CREATE: u32 = 2;
/// 測ったページの旗 (PSP_DLGINDIRECT | PSP_USETITLE | PSP_USECALLBACK)。
const PAGE_FLAGS: u32 = 0x0089;
/// TCM_INSERTITEMA。
const TCM_INSERTITEMA: u32 = 0x1307;
/// TCIF_TEXT。
const TCIF_TEXT: u32 = 0x0001;
/// WM_NOTIFY。
const WM_NOTIFY: u32 = 0x004E;
/// PSN_SETACTIVE。
const PSN_SETACTIVE: u32 = 0xFFFF_FF38;
/// PSN_QUERYINITIALFOCUS。
const PSN_QUERYINITIALFOCUS: u32 = 0xFFFF_FF2B;
/// SW_SHOW。
const SW_SHOW: u32 = 5;
/// WM_GETDLGCODE。
const WM_GETDLGCODE: u32 = 0x0087;
/// DM_SETDEFID。
const DM_SETDEFID: u32 = 0x0401;
/// DLGC_DEFPUSHBUTTON。
const DLGC_DEFPUSHBUTTON: u32 = 0x0010;
/// DLGC_UNDEFPUSHBUTTON。
const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
/// PSM_PRESSBUTTON。
const PSM_PRESSBUTTON: u32 = 0x0471;
/// PSM のメッセージの番号の始めと終わり。
const PSM_FIRST: u32 = 0x0465;
const PSM_LAST: u32 = 0x04A5;
/// PSBTN_OK。
const PSBTN_OK: u32 = 3;
/// PSM_SETCURSEL。
const PSM_SETCURSEL: u32 = 0x0465;
/// TCM_SETCURSEL。
const TCM_SETCURSEL: u32 = 0x130C;
/// PSBTN_APPLYNOW。
const PSBTN_APPLYNOW: u32 = 4;
/// PSM_CHANGED。
const PSM_CHANGED: u32 = 0x0468;
/// PSM_GETCURRENTPAGEHWND。
const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
/// 適用のボタンの番号。
const APPLY_ID: u32 = 0x3021;
/// SWP_NOSIZE。
const SWP_NOSIZE: u32 = 0x0001;
/// SWP_NOMOVE。
const SWP_NOMOVE: u32 = 0x0002;
/// BM_SETSTYLE。
const BM_SETSTYLE: u32 = 0x00F4;
/// WM_ERASEBKGND。
const WM_ERASEBKGND: u32 = 0x0014;
/// WM_PAINT。
const WM_PAINT: u32 = 0x000F;
/// WM_NCPAINT。
const WM_NCPAINT: u32 = 0x0085;
/// DWLP_MSGRESULT。
const DWLP_MSGRESULT: u32 = 0;
/// PSBTN_CANCEL。
const PSBTN_CANCEL: u32 = 5;
/// PSN_QUERYCANCEL。
const PSN_QUERYCANCEL: u32 = 0xFFFF_FF2F;
/// PSN_RESET。
const PSN_RESET: u32 = 0xFFFF_FF35;
/// PSN_KILLACTIVE。
const PSN_KILLACTIVE: u32 = 0xFFFF_FF37;
/// PSN_APPLY。
const PSN_APPLY: u32 = 0xFFFF_FF36;
/// 適用の後にページが受ける知らせ (-211)。
const PSN_APPLIED: u32 = 0xFFFF_FF2D;
/// WM_COMMAND。
const WM_COMMAND: u32 = 0x0111;
/// IDOK。
const IDOK: u32 = 1;
/// IDCANCEL。
const IDCANCEL: u32 = 2;
/// タブのコントロールのクラス。
const TAB_CLASS: &[u8] = b"SysTabControl32\0";

pub static APIS: [Api; 1] = [api!(Comctl32, "PropertySheetA", property_sheet_a)];

/// PROPSHEETHEADERA の、後で使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sheet {
    /// hInstance。
    #[save(1)]
    instance: u32,
    /// pszCaption。
    #[save(2)]
    caption: u32,
    /// pfnCallback。
    #[save(3)]
    callback: u32,
    /// 始めのページの写しの番地。
    #[save(4, absent = 0)]
    page: u32,
    /// phpage の配列の番地。
    #[save(5, absent = 0)]
    list: u32,
    /// ページの数。
    #[save(6, absent = 1)]
    pages: u32,
}

/// ページを作った後の、置き直すシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Frame {
    /// ヘッダーの欄。
    #[save(1)]
    sheet: Sheet,
    /// シートのウィンドウ。
    #[save(2)]
    hwnd: u32,
    /// ページのウィンドウ。
    #[save(3)]
    page: u32,
    /// 長方形を受ける 32 バイトのブロック (二つ分)。
    #[save(4)]
    scratch: u32,
    /// ページのウィンドウの大きさ。
    #[save(5)]
    template: layout::Extent,
    /// シートの新しいウィンドウの大きさ。
    #[save(6)]
    window: layout::Extent,
    /// シートの左上 (画面の座標)。
    #[save(7)]
    left: i32,
    #[save(8)]
    top: i32,
    /// ページを見せて焦点を置いた後にすること。
    #[save(9, absent = After::Opening)]
    after: After,
}

/// ページを見せて焦点を置いた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// シートを開いた所。WM_INITDIALOG を終える。
    #[save(1)]
    Opening,
    /// 適用の後の見せ直し。ページへ知らせ (-211) を送る。
    #[save(2)]
    Applying {
        #[save(1)]
        closing: Closing,
    },
    /// ページの切り替えの見せ直し。前のページ (`closing.page`) を隠し、PSM_SETCURSEL に TRUE を答える。
    #[save(3)]
    Switching {
        #[save(1)]
        closing: Closing,
    },
}

/// シートの一つのページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Slot {
    /// ページの写しの番地。
    #[save(1)]
    copy: u32,
    /// ページのウィンドウ。作る前は 0。
    #[save(2)]
    window: u32,
}

/// 切り替えている途中のシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Switch {
    /// PSHNOTIFY と前のページ。
    #[save(1)]
    closing: Closing,
    /// 切り替える先の番号。
    #[save(2)]
    index: u32,
}

/// 開いているシート。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Open {
    /// 今のページのウィンドウ。
    #[save(1)]
    page: u32,
    /// 開き終えたシートの置き場。開く途中は無い。
    #[save(2, absent = None)]
    shown: Option<Frame>,
    /// 適用したことがあるか (PropertySheetA の答えが 1 になる)。
    #[save(3, absent = false)]
    applied: bool,
    /// 全てのページ。
    #[save(4, absent = Vec::new())]
    pages: Vec<Slot>,
    /// ページを切り替えている間か。この間の WM_ERASEBKGND は何も塗らずに 0 を答える。
    #[save(5, absent = false)]
    switching: bool,
    /// 切り替えで隠し、次のシートの WM_PAINT で WM_NCPAINT を送るページ。無ければ 0。
    #[save(6, absent = 0)]
    hidden: u32,
}

/// ページへ知らせを送っているシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Closing {
    /// シートのウィンドウ。
    #[save(1)]
    hwnd: u32,
    /// 今のページのウィンドウ。
    #[save(2)]
    page: u32,
    /// ページへ送る PSHNOTIFY。
    #[save(3)]
    header: u32,
}

/// 閉じるシートが今のページへ送る知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Notice {
    KillActive,
    Apply,
    ApplyNow,
    Applied,
    QueryCancel,
    Reset,
}

impl Notice {
    /// NMHDR の code。
    const fn code(self) -> u32 {
        match self {
            Notice::KillActive => PSN_KILLACTIVE,
            Notice::Apply | Notice::ApplyNow => PSN_APPLY,
            Notice::Applied => PSN_APPLIED,
            Notice::QueryCancel => PSN_QUERYCANCEL,
            Notice::Reset => PSN_RESET,
        }
    }

    /// PSHNOTIFY の lParam。OK の適用と適用の後の知らせだけが 1 (guest/sheetone.golden・guest/sheetapply.golden)。
    const fn lparam(self) -> u32 {
        match self {
            Notice::Apply | Notice::Applied => 1,
            Notice::KillActive | Notice::ApplyNow | Notice::QueryCancel | Notice::Reset => 0,
        }
    }
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSCB_PRECREATE が戻った。`block` は枠のひな形。
    #[save(1)]
    Precreated {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        block: u32,
    },
    /// DialogBoxIndirectParamA が戻った。`block` は枠のひな形、`cookie` は WM_INITDIALOG へ渡した欄。
    #[save(2)]
    Closed {
        #[save(1)]
        block: u32,
        #[save(2)]
        cookie: u32,
        /// phpage の配列の番地。ページが一つのシートの保存は持たない。
        #[save(3, absent = 0)]
        list: u32,
        /// ページの数。
        #[save(4, absent = 1)]
        count: u32,
    },
    /// SetWindowTextA が戻った。
    #[save(3)]
    Titled {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// MapDialogRect が戻った。`rect` はタブの長方形。
    #[save(4)]
    Mapped {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        rect: u32,
    },
    /// CreateWindowExA がタブを作った。`class` はクラスの名前。
    #[save(5)]
    Tabbed {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        class: u32,
    },
    /// ダイアログの WM_GETFONT が戻った。
    #[save(6)]
    Fonted {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        tab: u32,
    },
    /// タブの WM_SETFONT が戻った。
    #[save(7)]
    Ready {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// 始めのページの写しを持たない保存で、PSCB_INITIALIZED が戻った。
    #[save(8)]
    Pageless,
    /// PSCB_INITIALIZED が戻った。
    #[save(20)]
    Initialized {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// タブの TCM_INSERTITEMA が戻った。`item` は TCITEMA。
    #[save(9)]
    Inserted {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        item: u32,
        /// 差したタブの番号。
        #[save(4, absent = 0)]
        index: u32,
    },
    /// ページの PSPCB_CREATE が戻った。
    #[save(10)]
    Allowed {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// CreateDialogIndirectParamA がページを作った。
    #[save(11)]
    Created {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// ページの GetWindowRect が戻った。
    #[save(12)]
    PageMeasured {
        #[save(1)]
        frame: Frame,
    },
    /// シートの GetWindowRect が戻った。
    #[save(13)]
    SheetMeasured {
        #[save(1)]
        frame: Frame,
    },
    /// シートの GetClientRect が戻った。
    #[save(14)]
    ClientMeasured {
        #[save(1)]
        frame: Frame,
    },
    /// 置き直す `step` 番目のコントロールの GetDlgItem が戻った。
    #[save(15)]
    Found {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        step: u32,
    },
    /// 置き直す `step` 番目の呼び出しが戻った。
    #[save(16)]
    Placed {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        step: u32,
    },
    /// OK のボタンの GetDlgItem が戻った。
    #[save(17)]
    Focusing {
        #[save(1)]
        frame: Frame,
    },
    /// SetFocus が戻った。
    #[save(18)]
    Focused {
        #[save(1)]
        frame: Frame,
    },
    /// PSN_SETACTIVE の SendMessageA が戻った。
    #[save(19)]
    Activated,
    /// PSN_SETACTIVE が戻った。`header` は NMHDR。
    #[save(21)]
    Selected {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        header: u32,
    },
    /// ページを ShowWindow した。
    #[save(22)]
    Shown {
        #[save(1)]
        frame: Frame,
    },
    /// 初期フォーカスの候補の GetNextDlgTabItem が戻った。
    #[save(23)]
    Chosen {
        #[save(1)]
        frame: Frame,
    },
    /// 候補の WM_GETDLGCODE が戻った。
    #[save(24)]
    Coded {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
    },
    /// PSN_QUERYINITIALFOCUS が戻った。`header` は PSHNOTIFY。
    #[save(25)]
    Queried {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
        #[save(3)]
        header: u32,
    },
    /// 候補へ SetFocus した。
    #[save(26)]
    Held {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
    },
    /// フォーカスの移った後の WM_GETDLGCODE が戻った。
    #[save(27)]
    Recoded {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        control: u32,
    },
    /// 候補の GetDlgCtrlID が戻った。
    #[save(28)]
    Numbered {
        #[save(1)]
        frame: Frame,
    },
    /// ページへの DM_SETDEFID が戻った。
    #[save(29)]
    Defaulted,
    /// PSN_KILLACTIVE が戻った。
    #[save(30)]
    Leaving {
        #[save(1)]
        closing: Closing,
    },
    /// PSN_APPLY が戻った。
    #[save(31)]
    Applying {
        #[save(1)]
        closing: Closing,
        /// 知らせたページの番号。
        #[save(2, absent = 0)]
        index: u32,
    },
    /// 適用の後の知らせ (-211) が戻った。
    #[save(32)]
    Applied {
        #[save(1)]
        closing: Closing,
        /// 知らせたページの番号。
        #[save(2, absent = 0)]
        index: u32,
    },
    /// sakeuser32 の FinishDialog が戻った。
    #[save(33)]
    Ended,
    /// 閉じたシートのページの PSPCB_RELEASE が戻った。`result` は DialogBoxIndirectParamA の答え。
    #[save(34)]
    Releasing {
        #[save(1)]
        page: u32,
        #[save(2)]
        result: u32,
        /// phpage の配列の番地。
        #[save(3, absent = 0)]
        list: u32,
        /// まだ解いていない前の方のページの数。
        #[save(4, absent = 0)]
        left: u32,
    },
    /// PSN_QUERYCANCEL が戻った。
    #[save(35)]
    Cancelling {
        #[save(1)]
        closing: Closing,
    },
    /// PSN_RESET が戻った。
    #[save(36)]
    Reset {
        #[save(1)]
        closing: Closing,
        /// 知らせたページの番号。
        #[save(2, absent = 0)]
        index: u32,
    },
    /// 適用の PSN_KILLACTIVE が戻った。
    #[save(37)]
    Checking {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の PSN_APPLY が戻った。
    #[save(38)]
    Committing {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後、適用のボタンの GetDlgItem が戻った。
    #[save(39)]
    Settling {
        #[save(1)]
        closing: Closing,
    },
    /// 適用のボタンを EnableWindow で使えなくした。
    #[save(40)]
    Settled {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後のシートへの DM_SETDEFID が戻った。
    #[save(41)]
    Redefaulted {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後の知らせ (-211) が戻った。シートは開いたまま。
    #[save(42)]
    Kept {
        #[save(1)]
        closing: Closing,
    },
    /// PSM_CHANGED の適用のボタンの GetDlgItem が戻った。
    #[save(43)]
    Changing,
    /// 適用のボタンを EnableWindow で使えるようにした。
    #[save(44)]
    Changed,
    /// PSM_GETCURRENTPAGEHWND の答えを SetWindowLongA で置いた。
    #[save(45)]
    Answered,
    /// 適用の後の見せ直しで、ページへの DM_SETDEFID が戻った。
    #[save(46)]
    Reactivated {
        #[save(1)]
        closing: Closing,
    },
    /// 適用の後、今のページを SetWindowPos で一番上にした。
    #[save(47)]
    Raised {
        #[save(1)]
        frame: Frame,
    },
    /// 適用のボタンへの BM_SETSTYLE が戻った。
    #[save(48)]
    Unstyled {
        #[save(1)]
        closing: Closing,
        #[save(2)]
        button: u32,
    },
    /// 切り替えの前のページの PSN_KILLACTIVE が戻った。
    #[save(49)]
    Deselecting {
        #[save(1)]
        switch: Switch,
    },
    /// 切り替えのタブの GetDlgItem が戻った。
    #[save(50)]
    Tab {
        #[save(1)]
        switch: Switch,
    },
    /// TCM_SETCURSEL が戻った。
    #[save(51)]
    Selecting {
        #[save(1)]
        switch: Switch,
    },
    /// 初めて見せるページの PSPCB_CREATE が戻った。
    #[save(52)]
    Permitted {
        #[save(1)]
        switch: Switch,
    },
    /// 初めて見せるページを CreateDialogIndirectParamA が作った。
    #[save(53)]
    Added {
        #[save(1)]
        switch: Switch,
    },
    /// 切り替える先のページを SetWindowPos で置いて一番上にした。
    #[save(54)]
    Fronted {
        #[save(1)]
        frame: Frame,
    },
    /// 前のページを ShowWindow で隠した。
    #[save(55)]
    Covered {
        #[save(1)]
        frame: Frame,
    },
    /// 切り替えの後の既定のボタンの DM_SETDEFID が戻った。
    #[save(56)]
    Switched {
        #[save(1)]
        closing: Closing,
    },
    /// 隠したページへの WM_NCPAINT が戻った。
    #[save(57)]
    Framed,
    /// シートの消去を求め直した。
    #[save(58)]
    Exposed {
        #[save(1)]
        frame: Frame,
    },
}

/// user32 の関数 `name` を引数 `args` で呼び、戻ったら `stage` を続ける。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    Ok(call(target, args, stage))
}

fn call(target: u32, args: Vec<u32>, stage: Stage) -> Reply {
    let args = args.into_iter().map(Arg::Value).collect();
    Reply::Call(Callback { target, args, then: after(stage) })
}

fn after(stage: Stage) -> Then {
    leaf::then::<Comctl32>(&Next::Sheet(stage))
}

/// `address` の 4 バイトの語を `N` 個。読めなければ `End`。
fn words<const N: usize>(ctx: &mut Ctx<'_, '_, Comctl32>, address: u32) -> Result<[u32; N], End>
where
    [u32; N]: sake::win::abi::Layout,
{
    match ctx.read_or_raise::<[u32; N]>(Va::new(address))? {
        Ok(words) => Ok(words),
        Err(_) => Err(unsupported(API, Comctl32Case::SheetShape)),
    }
}

/// PropertySheetA(header)。
///
/// # 契約
/// - 拒む: 測った形 (持ち主の無い、PSH_USECALLBACK だけの、ハンドルのページ) の他なら `End`
/// - 後: 枠のひな形を作り、PSCB_PRECREATE を呼ぶ @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ひな形のブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn property_sheet_a(ctx: &mut Ctx<'_, '_, Comctl32>, (header,): (Va,)) -> Result<Reply, End> {
    let [_size, flags, parent, instance, _icon, caption, pages, start, list, callback] = words::<10>(ctx, header.get())?;
    if flags != PSH_USECALLBACK || parent != 0 || callback == 0 {
        return Err(unsupported(API, Comctl32Case::SheetShape));
    }
    if pages == 0 || start != 0 {
        return Err(unsupported(API, Comctl32Case::SheetPages));
    }
    // シートの大きさは始めのページから決める。大きさの違うページの混じる形は測っていない。
    let mut copies = Vec::new();
    for handle in handles(ctx, list, pages)? {
        copies.push(copy_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))?);
    }
    let page = copies.first().copied().ok_or(unsupported(API, Comctl32Case::SheetPages))?;
    let size = extent_of(ctx, page)?;
    for copy in copies {
        if extent_of(ctx, copy)? != size {
            return Err(unsupported(API, Comctl32Case::SheetPages));
        }
    }
    let block = block_of(ctx, API, &template::frame())?;
    let sheet = Sheet { instance, caption, callback, page, list, pages };
    Ok(call(callback, vec![0, PSCB_PRECREATE, block], Stage::Precreated { sheet, block }))
}

/// シートのダイアログの手続き。下の他は DefDlgProc に任せる (FALSE を返す)。
///
/// # 契約
/// - 拒む: WM_INITDIALOG の欄が読めないか、PSBTN_OK・PSBTN_CANCEL・PSBTN_APPLYNOW の PSM_PRESSBUTTON と PSM_CHANGED・PSM_GETCURRENTPAGEHWND・ハンドルを渡さない PSM_SETCURSEL の他の PSM のメッセージ (測っていない) なら `End`
/// - 後: WM_INITDIALOG は題名を置き、タブを作り、PSCB_INITIALIZED を呼ぶ @test(sake::guests sheetinit::the_default_host_matches_windows)。PSM_PRESSBUTTON の OK は今のページへ PSN_KILLACTIVE を送る @test(sake::guests sheetone::the_default_host_matches_windows)。Cancel は PSN_QUERYCANCEL を送る @test(sake::guests sheetcancel::the_default_host_matches_windows)。OK と Cancel の WM_COMMAND も同じ @test(sake::guests sheetcommand::the_default_host_matches_windows)。適用はシートを開いたまま今のページを見せ直す @test(sake::guests sheetapply::the_default_host_matches_windows)。PSM_SETCURSEL はページを切り替える @test(sake::guests sheettabs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn sheet_dialog_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match message.0 {
        WM_INITDIALOG => {}
        // ページの見せ隠しの間の背景の消去は、WM_CTLCOLORDLG を送らずに 0 を答える (guest/sheettabs.golden の erased 0)。
        WM_ERASEBKGND if ctx.dll().sheets.get(&hwnd.0).is_some_and(|open| open.switching) => return Ok(Reply::Return(TRUE)),
        // 切り替えで隠したページには、次の描画の消去の前に WM_NCPAINT が届く (guest/sheettabs.golden)。
        WM_PAINT if ctx.dll().sheets.get(&hwnd.0).is_some_and(|open| open.hidden != 0) => return uncovered(ctx, hwnd.0),
        PSM_PRESSBUTTON if wparam.0 == PSBTN_OK => return accept(ctx, hwnd.0),
        PSM_PRESSBUTTON if wparam.0 == PSBTN_CANCEL => return cancel(ctx, hwnd.0),
        PSM_SETCURSEL if lparam.0 == 0 => return switch(ctx, hwnd.0, wparam.0),
        PSM_PRESSBUTTON if wparam.0 == PSBTN_APPLYNOW => return apply_now(ctx, hwnd.0),
        PSM_CHANGED => return changed(ctx, hwnd.0, wparam.0),
        PSM_GETCURRENTPAGEHWND => return current(ctx, hwnd.0),
        PSM_FIRST..=PSM_LAST => return Err(unsupported(API, Comctl32Case::SheetMessage)),
        // ボタンの BN_CLICKED は、同じボタンの PSM_PRESSBUTTON と同じ順で閉じる。
        WM_COMMAND if wparam.0 == IDOK => return accept(ctx, hwnd.0),
        WM_COMMAND if wparam.0 == IDCANCEL => return cancel(ctx, hwnd.0),
        _ => return Ok(Reply::Return(0)),
    }
    let [instance, caption, callback, page, list, pages] = words::<6>(ctx, lparam.0)?;
    let hwnd = hwnd.0;
    let sheet = Sheet { instance, caption, callback, page, list, pages };
    user32(ctx, "SetWindowTextA", vec![hwnd, caption], Stage::Titled { sheet, hwnd })
}

/// 開いているシート `hwnd` を閉じ始める。PSHNOTIFY のブロックを取る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: シートと今のページと PSHNOTIFY の番地 @test(sake::guests sheetone::the_default_host_matches_windows)
fn closing(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Closing, End> {
    let page = open_of(ctx, hwnd)?.page;
    let header = block_of(ctx, API, &[0; 16])?;
    Ok(Closing { hwnd, page, header })
}

/// シート `hwnd` の OK: 今のページに PSN_KILLACTIVE を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: PSN_KILLACTIVE の SendMessageA @test(sake::guests sheetone::the_default_host_matches_windows)
fn accept(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let closing = closing(ctx, hwnd)?;
    tell(ctx, closing, Notice::KillActive, Stage::Leaving { closing })
}

/// シート `hwnd` の Cancel: 今のページに PSN_QUERYCANCEL を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: PSN_QUERYCANCEL の SendMessageA @test(sake::guests sheetcancel::the_default_host_matches_windows)
fn cancel(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let closing = closing(ctx, hwnd)?;
    tell(ctx, closing, Notice::QueryCancel, Stage::Cancelling { closing })
}

/// シート `hwnd` の適用: 今のページに PSN_KILLACTIVE を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: PSN_KILLACTIVE の SendMessageA @test(sake::guests sheetapply::the_default_host_matches_windows)
fn apply_now(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let closing = closing(ctx, hwnd)?;
    tell(ctx, closing, Notice::KillActive, Stage::Checking { closing })
}

/// phpage の配列 `list` の `count` 個のハンドル。
///
/// # 契約
/// - 拒む: 読めない配列は `End`
fn handles(ctx: &mut Ctx<'_, '_, Comctl32>, list: u32, count: u32) -> Result<Vec<u32>, End> {
    let mut handles = Vec::new();
    let mut at = list;
    for _ in 0..count {
        let [handle] = words::<1>(ctx, at)?;
        handles.push(handle);
        at = at.wrapping_add(4);
    }
    Ok(handles)
}

/// シート `sheet` の全てのページ (まだウィンドウは無い)。
///
/// # 契約
/// - 拒む: 読めない配列と、知らないページのハンドルは `End`
fn slots(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet) -> Result<Vec<Slot>, End> {
    // ページが一つのシートは始めのページの写しだけを持てばよい。
    if sheet.pages == 1 {
        return Ok(vec![Slot { copy: sheet.page, window: 0 }]);
    }
    let found = handles(ctx, sheet.list, sheet.pages)?;
    let copies = found.into_iter().map(|handle| copy_of(ctx, handle));
    copies.map(|copy| copy.map(|copy| Slot { copy, window: 0 }).ok_or(unsupported(API, Comctl32Case::UnknownPage))).collect()
}

/// ページを後ろから順に解く。残りの `left` 個が無くなれば PropertySheetA が `result` を返す。
///
/// # 契約
/// - 拒む: 読めない配列と、知らないページのハンドルは `End`
/// - 後: PSPCB_RELEASE の呼び返しか、戻り値 @test(sake::guests sheettabs::the_default_host_matches_windows)
fn release(ctx: &mut Ctx<'_, '_, Comctl32>, list: u32, left: u32, result: u32) -> Result<Reply, End> {
    if left == 0 {
        return Ok(Reply::Return(result));
    }
    let mut found = handles(ctx, list, left)?;
    let Some(handle) = found.pop() else { return Ok(Reply::Return(result)) };
    let copy = copy_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))?;
    let left = u32::try_from(found.len()).map_err(|_| unsupported(API, Comctl32Case::SheetPages))?;
    crate::sheet::release_of(ctx, copy, after(Stage::Releasing { page: handle, result, list, left }))
}

/// `index` 番目のタブをページの題名で差す。
///
/// # 契約
/// - 拒む: 読めないページは `End`
/// - 後: TCM_INSERTITEMA の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
fn insert_tab(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet, hwnd: u32, index: u32) -> Result<Reply, End> {
    let copy = if index == 0 {
        sheet.page
    } else {
        let found = handles(ctx, sheet.list, sheet.pages)?;
        let handle = found.get(sake::guest::host_len(index)).copied().ok_or(unsupported(API, Comctl32Case::SheetPages))?;
        copy_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))?
    };
    let [_, _, _, _, _, title, ..] = page_fields(ctx, copy)?;
    let item = block_of(ctx, API, &[TCIF_TEXT, 0, 0, title, 0, 0, 0].map(u32::to_le_bytes).concat())?;
    user32(ctx, "SendDlgItemMessageA", vec![hwnd, template::TAB_ID, TCM_INSERTITEMA, index, item], Stage::Inserted { sheet, hwnd, item, index })
}

/// ページの写し `page` のひな形の大きさ (cx と cy の 4 バイト)。
fn extent_of(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<u32, End> {
    let [_, _, _, pointer, ..] = page_fields(ctx, page)?;
    let [size] = words::<1>(ctx, pointer.wrapping_add(14))?;
    Ok(size)
}

/// 開いているシート `hwnd`。
fn open_of(ctx: &Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Open, End> {
    ctx.dll().sheets.get(&hwnd).cloned().ok_or(unsupported(API, Comctl32Case::SheetMessage))
}

/// PSM_CHANGED(`page`): 適用のボタンを使えるようにする。
///
/// # 契約
/// - 拒む: 開いていないシートと、今のページの他の番号は `End`
/// - 後: 適用のボタンの GetDlgItem @test(sake::guests sheetapply::the_default_host_matches_windows)
fn changed(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, page: u32) -> Result<Reply, End> {
    if open_of(ctx, hwnd)?.page != page {
        return Err(unsupported(API, Comctl32Case::SheetMessage));
    }
    user32(ctx, "GetDlgItem", vec![hwnd, APPLY_ID], Stage::Changing)
}

/// PSM_GETCURRENTPAGEHWND: 今のページをメッセージの答えに置く。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: DWLP_MSGRESULT への SetWindowLongA @test(sake::guests sheetapply::the_default_host_matches_windows)
fn current(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let page = open_of(ctx, hwnd)?.page;
    user32(ctx, "SetWindowLongA", vec![hwnd, DWLP_MSGRESULT, page], Stage::Answered)
}

/// PSM_SETCURSEL(`index`): 今のページに PSN_KILLACTIVE を送る。
///
/// # 契約
/// - 拒む: 開いていないシートと、今のページと無いページの番号は `End`
/// - 後: PSN_KILLACTIVE の SendMessageA @test(sake::guests sheettabs::the_default_host_matches_windows)
fn switch(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32) -> Result<Reply, End> {
    let open = open_of(ctx, hwnd)?;
    if slot(&open, index).is_none_or(|found| found.window == open.page) {
        return Err(unsupported(API, Comctl32Case::SheetMessage));
    }
    let switch = Switch { closing: closing(ctx, hwnd)?, index };
    tell(ctx, switch.closing, Notice::KillActive, Stage::Deselecting { switch })
}

/// シートの `index` 番目のページ。
fn slot(open: &Open, index: u32) -> Option<Slot> {
    open.pages.get(sake::guest::host_len(index)).copied()
}

/// `from` 番目からのウィンドウのある始めのページ (番号とウィンドウ)。
fn created_from(open: &Open, from: u32) -> Option<(u32, u32)> {
    (0..).zip(&open.pages).find(|(index, page)| *index >= from && page.window != 0).map(|(index, page)| (index, page.window))
}

/// `end` 番目より前のウィンドウのある終わりのページ (番号とウィンドウ)。
fn created_before(open: &Open, end: u32) -> Option<(u32, u32)> {
    (0..).zip(&open.pages).take_while(|(index, _)| *index < end).filter(|(_, page)| page.window != 0).last().map(|(index, page)| (index, page.window))
}

/// 切り替える先のページのウィンドウ `window` を置いて一番上にする。`first` は作ったばかりか。
///
/// # 契約
/// - 拒む: 開き終えていないシートは `End`
/// - 後: SetWindowPos の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows)
fn front(ctx: &mut Ctx<'_, '_, Comctl32>, switch: Switch, window: u32, first: bool) -> Result<Reply, End> {
    let shown = open_of(ctx, switch.closing.hwnd)?.shown.ok_or(unsupported(API, Comctl32Case::SheetMessage))?;
    let frame = Frame { page: window, after: After::Switching { closing: switch.closing }, ..shown };
    let args = if first {
        let area = layout::moves(&plan(frame.template), frame.window)
            .iter()
            .find_map(|next| match (next.target, next.act) {
                (layout::Target::Page, layout::Act::Raise(area)) => Some(area),
                _ => None,
            })
            .ok_or(unsupported(API, Comctl32Case::SheetPages))?;
        let [x, y, width, height] = [area.x, area.y, area.size.width, area.size.height].map(i32::cast_unsigned);
        vec![window, 0, x, y, width, height, 0]
    } else {
        vec![window, 0, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE]
    };
    user32(ctx, "SetWindowPos", args, Stage::Fronted { frame })
}

/// `from` 番目からの作ったページに順に PSN_APPLY を送る。送り終えれば後ろから -211 を送る。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: SendMessageA @test(sake::guests sheettabs::the_default_host_matches_windows)
fn apply_from(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, from: u32) -> Result<Reply, End> {
    let open = open_of(ctx, closing.hwnd)?;
    let Some((index, page)) = created_from(&open, from) else {
        let end = u32::try_from(open.pages.len()).map_err(|_| unsupported(API, Comctl32Case::SheetPages))?;
        return applied_before(ctx, closing, end);
    };
    let closing = Closing { page, ..closing };
    tell(ctx, closing, Notice::Apply, Stage::Applying { closing, index })
}

/// `end` 番目より前の作ったページに後ろから順に -211 を送る。送り終えればシートを 1 で終える。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: SendMessageA か FinishDialog @test(sake::guests sheettabs::the_default_host_matches_windows)
fn applied_before(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, end: u32) -> Result<Reply, End> {
    let Some((index, page)) = created_before(&open_of(ctx, closing.hwnd)?, end) else {
        return finish(ctx, closing, 1);
    };
    let closing = Closing { page, ..closing };
    tell(ctx, closing, Notice::Applied, Stage::Applied { closing, index })
}

/// `from` 番目からの作ったページに順に PSN_RESET を送る。送り終えればシートを終える (適用していれば 1)。
///
/// # 契約
/// - 拒む: 開いていないシートは `End`
/// - 後: SendMessageA か FinishDialog @test(sake::guests sheettabs::the_default_host_matches_windows)
fn reset_from(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, from: u32) -> Result<Reply, End> {
    let open = open_of(ctx, closing.hwnd)?;
    let Some((index, page)) = created_from(&open, from) else {
        return finish(ctx, closing, u32::from(open.applied));
    };
    let closing = Closing { page, ..closing };
    tell(ctx, closing, Notice::Reset, Stage::Reset { closing, index })
}

/// 今のページの初期フォーカスの候補を GetNextDlgTabItem で探す。
fn choose(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame) -> Result<Reply, End> {
    user32(ctx, "GetNextDlgTabItem", vec![frame.page, 0, 0], Stage::Chosen { frame })
}

/// 既定のボタンを置いた後に続ける段。
const fn settled(after: After) -> Stage {
    match after {
        After::Opening => Stage::Defaulted,
        After::Applying { closing } => Stage::Reactivated { closing },
        After::Switching { closing } => Stage::Switched { closing },
    }
}

/// 閉じるシートの今のページに知らせ `notice` を送る。
///
/// # 契約
/// - 拒む: PSHNOTIFY を書けなければ `End`
/// - 後: SendMessageA @test(sake::guests sheetcancel::the_default_host_matches_windows)
fn tell(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, notice: Notice, stage: Stage) -> Result<Reply, End> {
    let header = [closing.hwnd, 0, notice.code(), notice.lparam()].map(u32::to_le_bytes).concat();
    sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(closing.header), &header), API, Comctl32Case::OutOfHeap)?;
    user32(ctx, "SendMessageA", vec![closing.page, WM_NOTIFY, 0, closing.header], stage)
}

/// 閉じるシートの知らせを終えて、ダイアログを `result` で終える。
///
/// # 契約
/// - 後: sakeuser32 の FinishDialog @test(sake::guests sheetcancel::the_default_host_matches_windows)
fn finish(ctx: &mut Ctx<'_, '_, Comctl32>, closing: Closing, result: u32) -> Result<Reply, End> {
    ctx.heap_return(closing.header, "閉じるシートの PSHNOTIFY")?;
    ctx.dll_mut().sheets.remove(&closing.hwnd);
    let target = ctx.whole().0.api_gate(Dll::Sakeuser32, "FinishDialog")?;
    Ok(call(target, vec![closing.hwnd, result], Stage::Ended))
}

/// ページが 0 (続ける) の他を答えれば拒む。
fn accepted(result: u32) -> Result<(), End> {
    if result == 0 { Ok(()) } else { Err(unsupported(API, Comctl32Case::SheetNotify)) }
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形 (部品を変えたひな形、ページの生成) なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Precreated { sheet, block } => {
            let length = u32::try_from(template::frame().len()).map_err(|_| unsupported(API, Comctl32Case::OutOfHeap))?;
            let found = read_bytes(ctx.process(), ctx.env(), block, Length::Counted(length))?
                .ok_or(unsupported(API, Comctl32Case::SheetShape))?;
            let dialog = template::without_tab(&found).ok_or(unsupported(API, Comctl32Case::SheetChangedItems))?;
            sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &dialog), API, Comctl32Case::OutOfHeap)?;
            let cookie = block_of(ctx, API, &[sheet.instance, sheet.caption, sheet.callback, sheet.page, sheet.list, sheet.pages].map(u32::to_le_bytes).concat())?;
            let proc = ctx.whole().0.api_gate(Dll::Sakecomctl32, "PropSheetDlgProc")?;
            user32(ctx, "DialogBoxIndirectParamA", vec![sheet.instance, block, 0, proc, cookie], Stage::Closed { block, cookie, list: sheet.list, count: sheet.pages })
        }
        Stage::Closed { block, cookie, list, count } => {
            let [_, _, _, page] = words::<4>(ctx, cookie)?;
            for taken in [block, cookie] {
                ctx.heap_return(taken, "プロパティシートの枠のブロック")?;
            }
            if count == 1 {
                let handle = crate::sheet::handle_of(page);
                return crate::sheet::release_of(ctx, page, after(Stage::Releasing { page: handle, result, list, left: 0 }));
            }
            release(ctx, list, count, result)
        }
        Stage::Releasing { page, result, list, left } => {
            crate::sheet::released(ctx, page)?;
            release(ctx, list, left, result)
        }
        Stage::Leaving { closing } => {
            accepted(result)?;
            apply_from(ctx, closing, 0)
        }
        Stage::Applying { closing, index } => {
            accepted(result)?;
            apply_from(ctx, closing, index.saturating_add(1))
        }
        Stage::Applied { closing, index } => applied_before(ctx, closing, index),
        Stage::Cancelling { closing } => {
            accepted(result)?;
            reset_from(ctx, closing, 0)
        }
        Stage::Reset { closing, index } => reset_from(ctx, closing, index.saturating_add(1)),
        Stage::Checking { closing } => {
            accepted(result)?;
            tell(ctx, closing, Notice::ApplyNow, Stage::Committing { closing })
        }
        Stage::Committing { closing } => {
            accepted(result)?;
            // 二つ以上のページを作ったシートの適用は測っていない。
            if open_of(ctx, closing.hwnd)?.pages.iter().filter(|page| page.window != 0).count() > 1 {
                return Err(unsupported(API, Comctl32Case::SheetPages));
            }
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&closing.hwnd) {
                open.applied = true;
            }
            user32(ctx, "GetDlgItem", vec![closing.hwnd, APPLY_ID], Stage::Settling { closing })
        }
        // 使えなくする前に、既定のボタンの様式を外して描き直させる (guest/sheetapply.golden の適用のボタンの BM_SETSTYLE)。
        Stage::Settling { closing } => user32(ctx, "SendMessageA", vec![result, BM_SETSTYLE, 0, TRUE], Stage::Unstyled { closing, button: result }),
        Stage::Unstyled { closing, button } => user32(ctx, "EnableWindow", vec![button, 0], Stage::Settled { closing }),
        Stage::Settled { closing } => user32(ctx, "SendMessageA", vec![closing.hwnd, DM_SETDEFID, IDOK, 0], Stage::Redefaulted { closing }),
        Stage::Redefaulted { closing } => {
            // 適用の後は、開いた時と同じ順で今のページを見せ直す。
            let shown = open_of(ctx, closing.hwnd)?.shown.ok_or(unsupported(API, Comctl32Case::SheetMessage))?;
            let frame = Frame { after: After::Applying { closing }, ..shown };
            user32(ctx, "SetWindowPos", vec![frame.page, 0, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE], Stage::Raised { frame })
        }
        Stage::Raised { frame } => activate(ctx, frame),
        Stage::Kept { closing } => {
            ctx.heap_return(closing.header, "適用の PSHNOTIFY")?;
            Ok(Reply::Return(0))
        }
        Stage::Deselecting { switch } => {
            accepted(result)?;
            ctx.heap_return(switch.closing.header, "切り替えの PSHNOTIFY")?;
            user32(ctx, "GetDlgItem", vec![switch.closing.hwnd, template::TAB_ID], Stage::Tab { switch })
        }
        Stage::Tab { switch } => {
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&switch.closing.hwnd) {
                open.switching = true;
            }
            user32(ctx, "SendMessageA", vec![result, TCM_SETCURSEL, switch.index, 0], Stage::Selecting { switch })
        }
        Stage::Selecting { switch } => {
            let open = open_of(ctx, switch.closing.hwnd)?;
            let next = slot(&open, switch.index).ok_or(unsupported(API, Comctl32Case::SheetPages))?;
            if next.window != 0 {
                return front(ctx, switch, next.window, false);
            }
            let [_, _, _, _, _, _, _, _, callback, _] = page_fields(ctx, next.copy)?;
            Ok(call(callback, vec![0, PSPCB_CREATE, next.copy], Stage::Permitted { switch }))
        }
        Stage::Permitted { switch } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            let open = open_of(ctx, switch.closing.hwnd)?;
            let next = slot(&open, switch.index).ok_or(unsupported(API, Comctl32Case::SheetPages))?;
            let shown = open.shown.ok_or(unsupported(API, Comctl32Case::SheetMessage))?;
            create_page(ctx, Sheet { page: next.copy, ..shown.sheet }, switch.closing.hwnd, Stage::Added { switch })
        }
        Stage::Added { switch } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&switch.closing.hwnd)
                && let Some(page) = open.pages.get_mut(sake::guest::host_len(switch.index))
            {
                page.window = result;
            }
            front(ctx, switch, result, true)
        }
        Stage::Fronted { frame } => {
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&frame.hwnd) {
                open.page = frame.page;
                open.shown = Some(Frame { after: After::Opening, ..frame });
            }
            activate(ctx, frame)
        }
        Stage::Covered { frame } => {
            if let (Some(open), After::Switching { closing }) = (ctx.dll_mut().sheets.get_mut(&frame.hwnd), frame.after) {
                open.switching = false;
                open.hidden = closing.page;
            }
            // 見せ隠しの間に 0 と答えた消去は、次のシートの WM_PAINT でもう一度届く (guest/sheettabs.golden の erased 1)。
            let target = ctx.whole().0.api_gate(Dll::Sakeuser32, "EraseAgain")?;
            Ok(call(target, vec![frame.hwnd], Stage::Exposed { frame }))
        }
        Stage::Exposed { frame } => choose(ctx, frame),
        Stage::Changing => user32(ctx, "EnableWindow", vec![result, 1], Stage::Changed),
        Stage::Answered => Ok(Reply::Return(1)),
        Stage::Titled { sheet, hwnd } => {
            let rect = block_of(ctx, API, &template::TAB_UNITS.map(u32::to_le_bytes).concat())?;
            user32(ctx, "MapDialogRect", vec![hwnd, rect], Stage::Mapped { sheet, hwnd, rect })
        }
        Stage::Mapped { sheet, hwnd, rect } => {
            let [left, top, right, bottom] = words::<4>(ctx, rect)?.map(u32::cast_signed);
            ctx.heap_return(rect, "タブの長方形")?;
            let area = layout::area_of(layout::Edges { left, top, right, bottom });
            let class = block_of(ctx, API, TAB_CLASS)?;
            // クラスの名前の終わりの 0 を、空の題名にする。
            let empty = class.wrapping_add(15);
            let args = vec![
                WS_EX_NOPARENTNOTIFY, class, empty, template::TAB_STYLE, area.x.cast_unsigned(), area.y.cast_unsigned(),
                area.size.width.cast_unsigned(), area.size.height.cast_unsigned(), hwnd, template::TAB_ID, sheet.instance, 0,
            ];
            user32(ctx, "CreateWindowExA", args, Stage::Tabbed { sheet, hwnd, class })
        }
        Stage::Tabbed { sheet, hwnd, class } => {
            ctx.heap_return(class, "タブのクラスの名前")?;
            user32(ctx, "SendMessageA", vec![hwnd, WM_GETFONT, 0, 0], Stage::Fonted { sheet, hwnd, tab: result })
        }
        Stage::Fonted { sheet, hwnd, tab } => user32(ctx, "SendMessageA", vec![tab, WM_SETFONT, result, 0], Stage::Ready { sheet, hwnd }),
        Stage::Ready { sheet, hwnd } => insert_tab(ctx, sheet, hwnd, 0),
        Stage::Inserted { sheet, hwnd, item, index } => {
            ctx.heap_return(item, "タブの見出しの TCITEMA")?;
            let next = index.saturating_add(1);
            if next < sheet.pages {
                return insert_tab(ctx, sheet, hwnd, next);
            }
            Ok(call(sheet.callback, vec![hwnd, PSCB_INITIALIZED, 0], Stage::Initialized { sheet, hwnd }))
        }
        // ページの写しが NULL なのは、写しを持たない保存から続けたシート。
        Stage::Pageless | Stage::Initialized { sheet: Sheet { page: 0, .. }, .. } => Err(unsupported(API, Comctl32Case::SheetPages)),
        Stage::Initialized { sheet, hwnd } => {
            let [_, _, _, _, _, _, _, _, callback, _] = page_fields(ctx, sheet.page)?;
            Ok(call(callback, vec![0, PSPCB_CREATE, sheet.page], Stage::Allowed { sheet, hwnd }))
        }
        Stage::Allowed { sheet, hwnd } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            create_page(ctx, sheet, hwnd, Stage::Created { sheet, hwnd })
        }
        Stage::Created { sheet, hwnd } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            let mut pages = slots(ctx, sheet)?;
            if let Some(first) = pages.first_mut() {
                first.window = result;
            }
            ctx.dll_mut().sheets.insert(hwnd, Open { page: result, shown: None, applied: false, pages, switching: false, hidden: 0 });
            let scratch = block_of(ctx, API, &[0; 32])?;
            let nothing = layout::Extent { width: 0, height: 0 };
            let frame = Frame { sheet, hwnd, page: result, scratch, template: nothing, window: nothing, left: 0, top: 0, after: After::Opening };
            user32(ctx, "GetWindowRect", vec![result, scratch], Stage::PageMeasured { frame })
        }
        Stage::PageMeasured { frame } => {
            let template = layout::area_of(edges(ctx, frame.scratch)?).size;
            let frame = Frame { template, ..frame };
            user32(ctx, "GetWindowRect", vec![frame.hwnd, frame.scratch], Stage::SheetMeasured { frame })
        }
        Stage::SheetMeasured { frame } => {
            user32(ctx, "GetClientRect", vec![frame.hwnd, frame.scratch.wrapping_add(16)], Stage::ClientMeasured { frame })
        }
        Stage::ClientMeasured { frame } => {
            let window = edges(ctx, frame.scratch)?;
            let inner = edges(ctx, frame.scratch.wrapping_add(16))?;
            ctx.heap_return(frame.scratch, "長方形を受けるブロック")?;
            let client = plan(frame.template).client;
            place(ctx, Frame { window: layout::framed(window, inner, client), left: window.left, top: window.top, ..frame }, 0)
        }
        Stage::Found { frame, step } => move_to(ctx, frame, step, result),
        Stage::Placed { frame, step } => place(ctx, frame, step.saturating_add(1)),
        Stage::Focusing { frame } => user32(ctx, "SetFocus", vec![result], Stage::Focused { frame }),
        Stage::Focused { frame } => {
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&frame.hwnd) {
                open.shown = Some(frame);
            }
            activate(ctx, frame)
        }
        Stage::Activated => Err(unsupported(API, Comctl32Case::SheetNotify)),
        Stage::Selected { frame, header } => {
            ctx.heap_return(header, "PSN_SETACTIVE の NMHDR")?;
            // ページが他の番号を答えれば別のページへ移る (測っていない)。
            if result != 0 {
                return Err(unsupported(API, Comctl32Case::SheetNotify));
            }
            user32(ctx, "ShowWindow", vec![frame.page, SW_SHOW], Stage::Shown { frame })
        }
        Stage::Shown { frame } => match frame.after {
            After::Switching { closing } => user32(ctx, "ShowWindow", vec![closing.page, 0], Stage::Covered { frame }),
            After::Opening | After::Applying { .. } => choose(ctx, frame),
        },
        Stage::Chosen { frame } => user32(ctx, "SendMessageA", vec![result, WM_GETDLGCODE, 0, 0], Stage::Coded { frame, control: result }),
        Stage::Coded { frame, control } => {
            let header = block_of(ctx, API, &[frame.hwnd, 0, PSN_QUERYINITIALFOCUS, control].map(u32::to_le_bytes).concat())?;
            user32(ctx, "SendMessageA", vec![frame.page, WM_NOTIFY, 0, header], Stage::Queried { frame, control, header })
        }
        Stage::Queried { frame, control, header } => {
            ctx.heap_return(header, "PSN_QUERYINITIALFOCUS の PSHNOTIFY")?;
            // ページがフォーカスの行き先を選び直す形は測っていない。
            if result != 0 {
                return Err(unsupported(API, Comctl32Case::SheetNotify));
            }
            user32(ctx, "SetFocus", vec![control], Stage::Held { frame, control })
        }
        Stage::Held { frame, control } => user32(ctx, "SendMessageA", vec![control, WM_GETDLGCODE, 0, 0], Stage::Recoded { frame, control }),
        Stage::Recoded { frame, control } => {
            // 押しボタンでない行き先の既定の扱いは測っていない。
            if result & DLGC_UNDEFPUSHBUTTON != 0 {
                return user32(ctx, "GetDlgCtrlID", vec![control], Stage::Numbered { frame });
            }
            if result & DLGC_DEFPUSHBUTTON == 0 {
                return Err(unsupported(API, Comctl32Case::SheetNotify));
            }
            // 既定のままのボタンへ戻る時は、シートの既定を OK へ戻す (guest/sheettabs.golden)。
            let stage = settled(frame.after);
            user32(ctx, "SendMessageA", vec![frame.hwnd, DM_SETDEFID, IDOK, 0], stage)
        }
        Stage::Numbered { frame } => {
            let stage = settled(frame.after);
            user32(ctx, "SendMessageA", vec![frame.page, DM_SETDEFID, result, 0], stage)
        }
        Stage::Reactivated { closing } => tell(ctx, closing, Notice::Applied, Stage::Kept { closing }),
        // PSM_SETCURSEL の答えは TRUE。
        Stage::Switched { closing } => user32(ctx, "SetWindowLongA", vec![closing.hwnd, DWLP_MSGRESULT, TRUE], Stage::Answered),
        // WM_INITDIALOG の答えは FALSE (フォーカスは置き済み)。PSM_PRESSBUTTON の答えも 0 (guest/sheetone.golden の answered)。
        Stage::Defaulted | Stage::Ended | Stage::Changed | Stage::Framed => Ok(Reply::Return(0)),
    }
}

/// 今のページに PSN_SETACTIVE を送る。
///
/// # 契約
/// - 拒む: NMHDR のブロックを取れなければ `End`
/// - 後: PSN_SETACTIVE の SendMessageA @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows)
fn activate(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame) -> Result<Reply, End> {
    // 隠れたボタンへの SetFocus は ERROR_INVALID_HANDLE を残すが、PSN_SETACTIVE の時の最後のエラーは 0 (guest/sheetpage.golden)。
    ctx.set_last_error(WinError::SUCCESS)?;
    let header = block_of(ctx, API, &[frame.hwnd, 0, PSN_SETACTIVE, 0].map(u32::to_le_bytes).concat())?;
    user32(ctx, "SendMessageA", vec![frame.page, WM_NOTIFY, 0, header], Stage::Selected { frame, header })
}

/// シート `hwnd` の WM_PAINT: 切り替えで隠したページがあれば WM_NCPAINT を送る。描画は DefDlgProc に任せる。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: SendMessageA か FALSE @test(sake::guests sheettabs::the_default_host_matches_windows)
fn uncovered(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let Some(open) = ctx.dll_mut().sheets.get_mut(&hwnd) else { return Ok(Reply::Return(0)) };
    let page = std::mem::take(&mut open.hidden);
    if page == 0 {
        return Ok(Reply::Return(0));
    }
    user32(ctx, "SendMessageA", vec![page, WM_NCPAINT, 1, 0], Stage::Framed)
}

/// ページの写し `page` の初めの 10 語。
fn page_fields(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<[u32; 10], End> {
    words::<10>(ctx, page)
}

/// `address` の RECT。
fn edges(ctx: &mut Ctx<'_, '_, Comctl32>, address: u32) -> Result<layout::Edges, End> {
    let [left, top, right, bottom] = words::<4>(ctx, address)?.map(u32::cast_signed);
    Ok(layout::Edges { left, top, right, bottom })
}

/// ページの大きさ `template` のシートの置き場。
fn plan(template: layout::Extent) -> layout::Sheet {
    layout::sheet(template, layout::Shown { apply: true, help: false })
}

/// ページのひな形の様式を書き換えて、ページのダイアログを作る。
///
/// # 契約
/// - 拒む: 測った旗と様式の他のページなら `End`
/// - 後: CreateDialogIndirectParamA の呼び出し (lParam はページの写し) @test(sake::guests sheetpage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ひな形を書いた後で止まる
fn create_page(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet, hwnd: u32, stage: Stage) -> Result<Reply, End> {
    let [_, flags, instance, pointer, _, _, proc, ..] = page_fields(ctx, sheet.page)?;
    if flags != PAGE_FLAGS {
        return Err(unsupported(API, Comctl32Case::SheetPageShape));
    }
    let [given] = words::<1>(ctx, pointer)?;
    let style = template::page_style(given).ok_or(unsupported(API, Comctl32Case::SheetPageShape))?;
    sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(pointer), &style.to_le_bytes()), API, Comctl32Case::SheetPageShape)?;
    user32(ctx, "CreateDialogIndirectParamA", vec![instance, pointer, hwnd, proc, sheet.page], stage)
}

/// 置き直す `step` 番目のウィンドウを調べる。終わりなら OK のボタンへ焦点を移す。
///
/// # 契約
/// - 後: GetDlgItem か置き直しの呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
fn place(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame, step: u32) -> Result<Reply, End> {
    let Some(next) = next_move(frame, step) else {
        return user32(ctx, "GetDlgItem", vec![frame.hwnd, 1], Stage::Focusing { frame });
    };
    match next.target {
        layout::Target::Sheet => move_to(ctx, frame, step, frame.hwnd),
        layout::Target::Page => move_to(ctx, frame, step, frame.page),
        layout::Target::Item(id) => user32(ctx, "GetDlgItem", vec![frame.hwnd, id], Stage::Found { frame, step }),
    }
}

/// ウィンドウ `target` を、置き直す `step` 番目の場所へ移す。
///
/// # 契約
/// - 拒む: 置き直す順に無い番号なら `End`
/// - 後: MoveWindow・ShowWindow・SetWindowPos の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
fn move_to(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame, step: u32, target: u32) -> Result<Reply, End> {
    let next = next_move(frame, step).ok_or(unsupported(API, Comctl32Case::SheetPages))?;
    let stage = Stage::Placed { frame, step };
    let words = |area: layout::Area| [area.x, area.y, area.size.width, area.size.height].map(i32::cast_unsigned);
    match next.act {
        layout::Act::Put(area) => {
            let [x, y, width, height] = words(area);
            // シートは今の左上のまま大きさだけを変える。
            let (x, y) = if next.target == layout::Target::Sheet { (frame.left.cast_unsigned(), frame.top.cast_unsigned()) } else { (x, y) };
            user32(ctx, "MoveWindow", vec![target, x, y, width, height, 0], stage)
        }
        layout::Act::Hide => user32(ctx, "ShowWindow", vec![target, 0], stage),
        layout::Act::Raise(area) => {
            let [x, y, width, height] = words(area);
            user32(ctx, "SetWindowPos", vec![target, 0, x, y, width, height, 0], stage)
        }
    }
}

/// 置き直す `step` 番目。
fn next_move(frame: Frame, step: u32) -> Option<layout::Move> {
    layout::moves(&plan(frame.template), frame.window).get(sake::guest::host_len(step)).copied()
}
