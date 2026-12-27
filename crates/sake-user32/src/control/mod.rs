//! システムのコントロール (Static・Button・Edit・ComboBox と comctl32 の msctls_progress32) と、ダイアログのクラス #32770。
//!
//! コントロールの手続きはホストの [`control_proc`] (sakeuser32.dll の ControlProc の入口) で、ダイアログの手続きは user32 の
//! DefDlgProcA の入口。ゲストはその番地を GetWindowLongA (GWL_WNDPROC) で読んで CallWindowProcA で呼べ、ホストが送る
//! メッセージも同じ入口を通る。
//!
//! Windows 実機 (guest/dialog.golden) で測った作り方:
//! - ComboBox は WS_VSCROLL を外し、持ち主の描かない (CBS_OWNERDRAW* の無い) ものに CBS_HASSTRINGS を足す。高さはフォントの
//!   tmHeight + 8 で、テンプレートの高さは開いた一覧の高さ。CBS_DROPDOWN は番号 1001 の Edit の子 (様式 WS_CHILD | WS_VISIBLE |
//!   0x200 | ES_NOHIDESEL、CBS_AUTOHSCROLL なら ES_AUTOHSCROLL) を (3, 3) から右に SM_CXVSCROLL と 3、下に 3 を残して置く。
//! - msctls_progress32 は WS_BORDER を外し、WS_EX_CLIENTEDGE と WS_EX_WINDOWEDGE を外して WS_EX_STATICEDGE を足す。
//! - ダイアログ (DS_3DLOOK) の子は WS_BORDER を外して WS_EX_CLIENTEDGE を足す (Static・Button・Edit。msctls_progress32 はその後で
//!   WS_EX_CLIENTEDGE を WS_EX_STATICEDGE に替える)。
//! - SS_ETCHEDHORZ・SS_ETCHEDVERT と SS_SUNKEN の Static は WS_EX_STATICEDGE を足す。SS_ETCHEDHORZ は高さを 2 に、幅を 2 減らし、
//!   SS_ETCHEDVERT は幅を 2 に、高さを 2 減らす。SS_ETCHEDFRAME と SS_GRAYFRAME は枠を足さない (guest/dialog.golden の edge)。
//! - SS_BITMAP と刻んだ線の Static は WM_SETFONT を覚えない (WM_GETFONT が 0)。
//! - WM_GETDLGCODE: Static は DLGC_STATIC、押しボタンは DLGC_BUTTON | DLGC_UNDEFPUSHBUTTON、既定の押しボタンは
//!   DLGC_BUTTON | DLGC_DEFPUSHBUTTON、Edit は DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS (複数行は DLGC_WANTALLKEYS も)、
//!   ComboBox は DLGC_WANTCHARS | DLGC_WANTARROWS、msctls_progress32 は 0。
//! - CB_ADDSTRING は足した位置 (0 から)、CB_GETCOUNT は数。PBM_SETPOS は前の位置、PBM_GETPOS は今の位置。

use sake_user32_core::progress::Bar;
use sake_user32_core::template::Styles;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_geom::Size;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;

use sake::win::{Reply, state};
use sake_user32_core::selection::Selection;
use sake_user32_core::template::ItemClass;
use sake::win::callback::{Arg, Then};
use super::input::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};
use super::{Hwnd, Role};
use self::combo::List;

/// コントロールの手続きの名前 (sakeuser32.dll の表の行、crates/sake-user32/src/host.rs)。
pub(super) const CONTROL_PROC: &str = "ControlProc";
/// ComboBox の手続きの名前 (引き継いだクラスのウィンドウも受ける。[`super::derived::combo`])。
pub(super) const COMBO_PROC: &str = "ComboBoxProc";

/// WS_BORDER。
pub(super) const WS_BORDER: u32 = 0x0080_0000;
/// WS_VSCROLL。
const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_CHILD。
const WS_CHILD: u32 = super::family::WS_CHILD;
/// WS_EX_STATICEDGE。
pub(super) const WS_EX_STATICEDGE: u32 = 0x0002_0000;
/// WS_EX_CLIENTEDGE。
pub(super) const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// WS_EX_WINDOWEDGE。
const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;

/// SS_TYPEMASK。
pub(super) const SS_TYPEMASK: u32 = 0x1F;
/// SS_LEFT。
const SS_LEFT: u32 = 0x00;
/// SS_CENTER。
const SS_CENTER: u32 = 0x01;
/// SS_RIGHT。
const SS_RIGHT: u32 = 0x02;
/// SS_BITMAP。
const SS_BITMAP: u32 = 0x0E;
/// SS_GRAYFRAME。
const SS_GRAYFRAME: u32 = 0x08;
/// 塗りつぶした矩形と枠 (guest/dlgrects.golden)。
const SS_BLACKRECT: u32 = 0x04;
const SS_GRAYRECT: u32 = 0x05;
const SS_WHITERECT: u32 = 0x06;
const SS_BLACKFRAME: u32 = 0x07;
const SS_WHITEFRAME: u32 = 0x09;
/// SS_ETCHEDHORZ。
const SS_ETCHEDHORZ: u32 = 0x10;
/// SS_ETCHEDVERT。
const SS_ETCHEDVERT: u32 = 0x11;
/// SS_ETCHEDFRAME。
const SS_ETCHEDFRAME: u32 = 0x12;
/// SS_NOTIFY。
const SS_NOTIFY: u32 = 0x0100;
/// SS_SUNKEN。
const SS_SUNKEN: u32 = 0x1000;
/// SS_NOPREFIX。
const SS_NOPREFIX: u32 = 0x0080;
/// 測った Static の旗 (SS_NOPREFIX・SS_NOTIFY・SS_CENTERIMAGE・SS_SUNKEN)。
const STATIC_FLAGS: u32 = 0x0380 | SS_SUNKEN;
/// SS_REALSIZEIMAGE (測ったのは像の Static だけ、guest/dialog.golden の edge 0xd6)。
const SS_REALSIZEIMAGE: u32 = 0x0800;
/// 刻んだ線の太さ (WS_EX_STATICEDGE の二つ分)。
pub(super) const ETCHED_THICKNESS: i32 = 2;
/// BS_PUSHBUTTON。
const BS_PUSHBUTTON: u32 = 0x00;
/// BS_DEFPUSHBUTTON。
const BS_DEFPUSHBUTTON: u32 = 0x01;
/// BS_CHECKBOX。
const BS_CHECKBOX: u32 = 0x02;
/// BS_AUTOCHECKBOX。
const BS_AUTOCHECKBOX: u32 = 0x03;
/// BS_GROUPBOX。
const BS_GROUPBOX: u32 = 0x07;
/// ES_MULTILINE。
const ES_MULTILINE: u32 = 0x0004;
/// ES_AUTOVSCROLL・ES_AUTOHSCROLL・ES_NOHIDESEL・ES_READONLY・ES_MULTILINE・ES_LEFT。
const EDIT_STYLES: u32 = 0x0004 | 0x0040 | 0x0080 | 0x0100 | 0x0800;
/// PBS_SMOOTH。
const PBS_SMOOTH: u32 = 0x0001;
/// CBS_DROPDOWN。
const CBS_DROPDOWN: u32 = 0x0002;
/// CBS_AUTOHSCROLL。
const CBS_AUTOHSCROLL: u32 = 0x0040;
/// CBS_SORT。
const CBS_SORT: u32 = 0x0100;
/// CBS_HASSTRINGS。
const CBS_HASSTRINGS: u32 = 0x0200;
/// コンボボックスの中の Edit の番号。
pub(super) const COMBO_EDIT_ID: u32 = 1001;
/// コンボボックスの中の Edit の様式 (ES_COMBO の 0x200 と ES_NOHIDESEL)。
const COMBO_EDIT_STYLE: u32 = WS_CHILD | WS_VISIBLE | 0x0200 | 0x0100;
/// ES_AUTOHSCROLL。
const ES_AUTOHSCROLL: u32 = 0x0080;
/// コンボボックスの中の Edit の周りの余白 (Windows 実機 guest/dialog.golden の inner の rect)。
pub(super) const COMBO_EDIT_MARGIN: i32 = 3;
/// SM_CXVSCROLL (コンボボックスの開くボタンの幅)。
pub(super) use sake_user32_core::bar::SM_CXVSCROLL;
/// コンボボックスの高さの、フォントの tmHeight に足す数。
pub(super) const COMBO_EXTRA_HEIGHT: i32 = 8;

/// コントロールの種類ごとの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 文字の Static (SS_LEFT・SS_CENTER・SS_RIGHT)。
    #[save(1)]
    TextStatic,
    /// 像の Static (作るときは SS_BITMAP の像の無いもの)。
    #[save(2)]
    ImageStatic {
        /// STM_SETIMAGE で替えたビットマップ (0 は無い)。
        #[save(1)]
        image: u32,
    },
    /// 刻んだ線の Static (SS_ETCHEDHORZ・SS_ETCHEDVERT)。
    #[save(3)]
    EtchedStatic {
        /// 縦の線 (SS_ETCHEDVERT) か。
        #[save(1)]
        vertical: bool,
    },
    /// 枠の Static (SS_ETCHEDFRAME・SS_GRAYFRAME)。
    #[save(4)]
    FrameStatic,
    /// 押しボタン。
    #[save(5)]
    PushButton {
        /// 既定の押しボタン (BS_DEFPUSHBUTTON) か。
        #[save(1)]
        default: bool,
    },
    /// チェックボックス (BS_CHECKBOX・BS_AUTOCHECKBOX)。
    #[save(6)]
    CheckBox {
        /// 押すと印を自分で替える (BS_AUTOCHECKBOX) か。
        #[save(1)]
        automatic: bool,
        /// 印があるか。
        #[save(2)]
        checked: bool,
    },
    /// 組の枠 (BS_GROUPBOX)。
    #[save(7)]
    GroupBox,
    /// Edit。
    #[save(8)]
    Edit {
        /// 複数行 (ES_MULTILINE) か。
        #[save(1)]
        multiline: bool,
        /// コンボボックスの中の Edit か。
        #[save(2)]
        in_combo: bool,
        /// 選んだ文字の範囲。
        #[save(3)]
        selection: Selection,
    },
    /// CBS_DROPDOWN の ComboBox。
    #[save(9)]
    ComboBox {
        /// 一覧。
        #[save(1)]
        list: Box<List>,
        /// 開いた一覧の高さ (画素)。
        #[save(2)]
        dropped: i32,
    },
    /// msctls_progress32。
    #[save(10)]
    Progress {
        /// 範囲の下端。
        #[save(1)]
        low: i32,
        /// 範囲の上端。
        #[save(2)]
        high: i32,
        /// 位置。
        #[save(3)]
        pos: i32,
    },
    /// RICHEDIT ([`super::richedit`])。
    #[save(11)]
    RichEdit {
        /// 文字の数の上限 (EM_GETLIMITTEXT の答え)。
        #[save(1)]
        limit: u32,
        /// 空の文字の全体を選んでいるか (他の選択は、いつも文字の終わりの空の選択)。
        #[save(2)]
        whole: bool,
    },
    /// MessageBoxA の本文 (複数行の Static)。
    #[save(12)]
    MessageText,
    /// Common-Controls 6 の manifest のプロセスの msctls_progress32 (視覚スタイルの棒。[`crate::derived::progress`])。
    #[save(13)]
    ThemedProgress {
        /// 棒の状態。
        #[save(1)]
        bar: Box<Bar>,
    },
}

/// コントロールの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Control {
    /// 種類。
    #[save(1)]
    pub kind: Kind,
    /// WM_SETFONT で覚えたフォント (0 は無い)。
    #[save(2)]
    pub font: u32,
    /// 押しているか (ボタン)。
    #[save(3)]
    pub pressed: bool,
    /// ボタンの、マウスの捕まえ方 (捕まえていなければ `None`)。
    #[save(4)]
    pub hold: Option<super::seq::Hold>,
}

impl Control {
    /// 作ったばかりのコントロール (押していない)。
    ///
    /// # 契約
    /// - 後: 種類 `kind`・フォント `font` の、押していないコントロール @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(kind: Kind, font: u32) -> Self {
        Control { kind, font, pressed: false, hold: None }
    }
}

/// マウスのメッセージの受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mouse {
    /// 自分が受ける (WM_NCHITTEST に HTCLIENT)。
    Takes,
    /// 下のウィンドウへ通す (WM_NCHITTEST に HTTRANSPARENT)。
    Through,
    /// 止めてある: 当たりを尋ねられずに飛ばされ、下のウィンドウが受ける。
    Stopped,
    /// 測っていない。
    Unmeasured,
}

impl Kind {
    /// 様式 `style` の、見えるコントロールのマウスのメッセージの受け方 (Windows 実機 guest/ctlinput.golden の over.text・over.check、
    /// 止めたものは stopping.up・over.stopped)。
    ///
    /// # 契約
    /// - 後: 止めたものは飛ばされ、使えるボタンと縁の無い一行の Edit は受け、SS_NOTIFY の無い使える文字の Static と組の枠は通し、他は測っていない @kani(user_control_mouse) @test(sake::guests ctlinput::the_default_host_matches_windows)
    #[must_use]
    pub(crate) const fn mouse(&self, style: u32) -> Mouse {
        if style & super::family::WS_DISABLED != 0 {
            return Mouse::Stopped;
        }
        // 欄を分ける腕と条件を match に並べると、篩型の検査器が落ちる (docs/flux.md)。
        if let Self::Edit { multiline: false, in_combo: false, .. } = self
            && style & 0xFFFF & !ES_AUTOHSCROLL == 0
        {
            return Mouse::Takes;
        }
        match self {
            Self::PushButton { .. } | Self::CheckBox { .. } => Mouse::Takes,
            Self::TextStatic if style & SS_NOTIFY == 0 => Mouse::Through,
            Self::GroupBox | Self::MessageText => Mouse::Through,
            Self::TextStatic | Self::ImageStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::Edit { .. } | Self::ComboBox { .. } | Self::Progress { .. } | Self::ThemedProgress { .. } | Self::RichEdit { .. } => Mouse::Unmeasured,
        }
    }

    /// WM_SETFONT を覚えるか (像と刻んだ線と枠の Static は覚えない。Windows 実機 guest/dialog.golden の font。RICHEDIT の
    /// WM_GETFONT は WM_SETFONT の後も 0、guest/richedit.golden の rich.font_is_dialog)。
    ///
    /// # 契約
    /// - 後: 像・刻んだ線・枠の Static と RICHEDIT は偽、他は真 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn takes_font(&self) -> bool {
        !matches!(self, Self::ImageStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::RichEdit { .. })
    }

    /// 押せるボタン (押しボタンとチェックボックス) か。
    ///
    /// # 契約
    /// - 後: 押しボタンとチェックボックスは真、他は偽 @test(sake::guests dxclick::the_default_host_matches_windows)
    #[must_use]
    pub const fn presses(&self) -> bool {
        matches!(self, Self::PushButton { .. } | Self::CheckBox { .. })
    }

    /// WM_GETDLGCODE の答え (lParam が NULL のとき)。
    ///
    /// # 契約
    /// - 拒む: 測っていない RICHEDIT は `None`
    /// - 後: Windows 実機 (guest/dialog.golden の code) の値 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_dialog_codes)
    #[must_use]
    pub const fn dialog_code(&self) -> Option<u32> {
        const DLGC_WANTARROWS: u32 = 0x0001;
        const DLGC_WANTALLKEYS: u32 = 0x0004;
        const DLGC_HASSETSEL: u32 = 0x0008;
        const DLGC_DEFPUSHBUTTON: u32 = 0x0010;
        const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
        const DLGC_WANTCHARS: u32 = 0x0080;
        const DLGC_STATIC: u32 = 0x0100;
        const DLGC_BUTTON: u32 = 0x2000;
        Some(match self {
            Self::TextStatic | Self::ImageStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::GroupBox | Self::MessageText => DLGC_STATIC,
            Self::PushButton { default: true } => DLGC_BUTTON | DLGC_DEFPUSHBUTTON,
            Self::PushButton { default: false } => DLGC_BUTTON | DLGC_UNDEFPUSHBUTTON,
            Self::CheckBox { .. } => DLGC_BUTTON,
            Self::Edit { multiline: true, .. } => DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS | DLGC_WANTALLKEYS,
            Self::Edit { multiline: false, .. } => DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS,
            Self::ComboBox { .. } => DLGC_WANTCHARS | DLGC_WANTARROWS,
            Self::Progress { .. } | Self::ThemedProgress { .. } => 0,
            Self::RichEdit { .. } => return None,
        })
    }
}

/// テンプレートの項目から作るコントロールの形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// クラス。
    pub class: SystemClass,
    /// 作った後の様式。
    pub style: u32,
    /// 作った後の拡張の様式 (ダイアログの足す WS_EX_NOPARENTNOTIFY は含まない)。
    pub ex_style: u32,
    /// 種類。
    pub kind: Kind,
}

/// 項目のまわりの事情。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surroundings {
    /// 文字が空か。
    pub blank: bool,
    /// comctl32 を読み込んだか。
    pub comctl32: bool,
    /// Common-Controls 6 の manifest のプロセスか (進み具合の棒は視覚スタイルの棒になり、comctl32 はその時に読み込まれる)。
    pub version6: bool,
}

/// テンプレートの項目 (クラス `class`・様式 `style`・拡張の様式 `ex_style`・文字が空か `blank`) から作るコントロールの形。
/// `comctl32` は comctl32 を読み込んだか (msctls_progress32 のクラスがあるか)。版 6 の manifest のプロセス (`version6`) ではいつもクラスがある。
///
/// # 契約
/// - 拒む: 測っていないクラス・様式・拡張の様式、文字のある像の Static、comctl32 の無い msctls_progress32 ならその場合
/// - 後: Windows 実機 (guest/dialog.golden) の様式の変わり方と種類 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_plan_keeps_the_child_bits)
pub fn plan(class: &ItemClass, Styles { style, ex_style }: Styles, Surroundings { blank, comctl32, version6 }: Surroundings) -> Result<Plan, User32Case> {
    /// 子のウィンドウの様式で測った上位の旗 (WS_CHILD・WS_VISIBLE・WS_DISABLED・WS_BORDER・WS_GROUP・WS_TABSTOP)。
    const COMMON: u32 = 0x4000_0000 | 0x1000_0000 | 0x0800_0000 | WS_BORDER | 0x0002_0000 | 0x0001_0000;
    if style & WS_CHILD == 0 {
        return Err(User32Case::ControlWithoutChildStyle);
    }
    if ex_style != 0 {
        return Err(User32Case::UnmeasuredControlExtendedStyle);
    }
    // ダイアログの DS_3DLOOK: WS_BORDER を WS_EX_CLIENTEDGE に替える。
    let (style, ex_style) = if style & WS_BORDER != 0 { (style & !WS_BORDER, WS_EX_CLIENTEDGE) } else { (style, 0) };
    let body = style & 0xFFFF;
    let upper = style & 0xFFFF_0000;
    let class = match class {
        ItemClass::Named(name) => named(name),
        ItemClass::Button | ItemClass::Edit | ItemClass::Static | ItemClass::ListBox | ItemClass::ScrollBar | ItemClass::ComboBox => class.clone(),
    };
    match &class {
        ItemClass::Static => {
            let image_flags = if body & SS_TYPEMASK == SS_BITMAP { SS_REALSIZEIMAGE } else { 0 };
            if upper & !COMMON != 0 || body & !(SS_TYPEMASK | STATIC_FLAGS | image_flags) != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let sunken = if body & SS_SUNKEN != 0 { WS_EX_STATICEDGE } else { 0 };
            let (kind, edge) = match body & SS_TYPEMASK {
                SS_LEFT | SS_CENTER | SS_RIGHT => (Kind::TextStatic, sunken),
                SS_BITMAP if blank => (Kind::ImageStatic { image: 0 }, sunken),
                SS_BITMAP => return Err(User32Case::ImageStaticWithResource),
                SS_ETCHEDHORZ => (Kind::EtchedStatic { vertical: false }, WS_EX_STATICEDGE),
                SS_ETCHEDVERT => (Kind::EtchedStatic { vertical: true }, WS_EX_STATICEDGE),
                SS_ETCHEDFRAME | SS_GRAYFRAME | SS_BLACKRECT | SS_GRAYRECT | SS_WHITERECT | SS_BLACKFRAME | SS_WHITEFRAME => (Kind::FrameStatic, sunken),
                _ => return Err(User32Case::UnmeasuredControlStyle),
            };
            Ok(Plan { class: SystemClass::Static, style, ex_style: ex_style | edge, kind })
        }
        ItemClass::Button => {
            if upper & !COMMON != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let kind = match body {
                BS_PUSHBUTTON | BS_DEFPUSHBUTTON => Kind::PushButton { default: body == BS_DEFPUSHBUTTON },
                BS_CHECKBOX | BS_AUTOCHECKBOX => Kind::CheckBox { automatic: body == BS_AUTOCHECKBOX, checked: false },
                BS_GROUPBOX => Kind::GroupBox,
                _ => return Err(User32Case::UnmeasuredControlStyle),
            };
            Ok(Plan { class: SystemClass::Button, style, ex_style, kind })
        }
        ItemClass::Edit => {
            if upper & !COMMON != 0 || body & !EDIT_STYLES != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            Ok(Plan { class: SystemClass::Edit, style, ex_style, kind: Kind::Edit { multiline: body & ES_MULTILINE != 0, in_combo: false, selection: Selection::default() } })
        }
        ItemClass::ComboBox => {
            if upper & !(COMMON | WS_VSCROLL) != 0 || ex_style != 0 || body & !(CBS_DROPDOWN | CBS_AUTOHSCROLL | CBS_SORT) != 0 || body & 0x3 != CBS_DROPDOWN {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let style = (style & !WS_VSCROLL) | CBS_HASSTRINGS;
            Ok(Plan { class: SystemClass::ComboBox, style, ex_style, kind: Kind::ComboBox { list: Box::new(List::new(style & CBS_SORT != 0)), dropped: 0 } })
        }
        ItemClass::Named(name) if *name == PROGRESS_CLASS.encode_utf16().collect::<Vec<u16>>() => {
            if !comctl32 && !version6 {
                return Err(User32Case::ProgressWithoutComctl32);
            }
            if upper & !COMMON != 0 || body & !PBS_SMOOTH != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            // 版 6 の棒は縁の様式を持たず、絵の枠を自分で描く (guest/progcc6.golden の style と ex)。
            let edged = ex_style & !(WS_EX_CLIENTEDGE | WS_EX_WINDOWEDGE);
            let (style, ex_style) = if version6 { (style & !WS_BORDER, edged) } else { (style, edged | WS_EX_STATICEDGE) };
            let kind = if version6 { Kind::ThemedProgress { bar: Box::new(Bar::NEW) } } else { Kind::Progress { low: 0, high: 100, pos: 0 } };
            Ok(Plan { class: SystemClass::Progress, style, ex_style, kind })
        }
        ItemClass::ListBox | ItemClass::ScrollBar | ItemClass::Named(_) => Err(User32Case::UnmeasuredControlClass),
    }
}

/// 種類 `kind` のコントロールの、テンプレートから求めた大きさ `size` (`cx`, `cy`) を作った後の大きさにする。
///
/// # 契約
/// - 後: 横の刻んだ線は (`cx` - 2, 2)、縦の刻んだ線は (2, `cy` - 2)、他はそのまま (Windows 実機 guest/dialog.golden の edge) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_etched_size)
#[must_use]
pub const fn created_size(kind: &Kind, size: Size<i32>) -> Size<i32> {
    let Size { width: cx, height: cy } = size;
    match kind {
        Kind::EtchedStatic { vertical: false } => Size { width: cx.saturating_sub(ETCHED_THICKNESS), height: ETCHED_THICKNESS },
        Kind::EtchedStatic { vertical: true } => Size { width: ETCHED_THICKNESS, height: cy.saturating_sub(ETCHED_THICKNESS) },
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => size,
    }
}

/// テンプレートの項目のクラス `class` が msctls_progress32 か。
///
/// # 契約
/// - 後: 名前が msctls_progress32 なら真 @test(sake::guests progcc6::the_default_host_matches_windows)
#[must_use]
pub fn progress_class(class: &ItemClass) -> bool {
    matches!(class, ItemClass::Named(name) if *name == PROGRESS_CLASS.encode_utf16().collect::<Vec<u16>>())
}

/// msctls_progress32 の名前 (小文字。名前は大文字と小文字を区別しない)。
const PROGRESS_CLASS: &str = "msctls_progress32";

/// 名前で書いた項目のクラスを、システムのクラスの名前 (大文字と小文字を区別しない) なら番号のクラスにする。
///
/// # 契約
/// - 後: Button・Edit・Static・ListBox・ScrollBar・ComboBox の名前は番号のクラス、他は ASCII を小文字にした名前 @test(sake::guests dialog::the_default_host_matches_windows)
fn named(name: &[u16]) -> ItemClass {
    let lower: Vec<u16> = name.iter().map(|unit| if (u16::from(b'A')..=u16::from(b'Z')).contains(unit) { unit.saturating_add(0x20) } else { *unit }).collect();
    let is = |text: &str| lower.iter().copied().eq(text.encode_utf16());
    if is("button") {
        ItemClass::Button
    } else if is("edit") {
        ItemClass::Edit
    } else if is("static") {
        ItemClass::Static
    } else if is("listbox") {
        ItemClass::ListBox
    } else if is("scrollbar") {
        ItemClass::ScrollBar
    } else if is("combobox") {
        ItemClass::ComboBox
    } else {
        ItemClass::Named(lower)
    }
}

/// コンボボックスの中の Edit の様式。
///
/// # 契約
/// - 後: WS_CHILD | WS_VISIBLE | ES_COMBO | ES_NOHIDESEL、コンボボックスが CBS_AUTOHSCROLL なら ES_AUTOHSCROLL も (Windows 実機 guest/dialog.golden の inner) @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub const fn combo_edit_style(combo_style: u32) -> u32 {
    if combo_style & CBS_AUTOHSCROLL != 0 { COMBO_EDIT_STYLE | ES_AUTOHSCROLL } else { COMBO_EDIT_STYLE }
}

/// WM_DESTROY。
const WM_DESTROY: u32 = 0x0002;
/// WM_ENABLE。
const WM_ENABLE: u32 = super::family::WM_ENABLE;
/// WM_SETTEXT。
const WM_SETTEXT: u32 = 0x000C;
/// WM_GETTEXT。
const WM_GETTEXT: u32 = 0x000D;
/// WM_GETTEXTLENGTH。
const WM_GETTEXTLENGTH: u32 = 0x000E;
/// WM_CANCELMODE。
const WM_CANCELMODE: u32 = super::family::WM_CANCELMODE;
/// WM_SETFONT。
pub(super) const WM_SETFONT: u32 = 0x0030;
/// WM_GETFONT。
pub(super) const WM_GETFONT: u32 = 0x0031;
/// WM_NCDESTROY。
const WM_NCDESTROY: u32 = 0x0082;
/// WM_GETDLGCODE。
pub(super) const WM_GETDLGCODE: u32 = 0x0087;
/// STM_SETIMAGE。
const STM_SETIMAGE: u32 = 0x0172;
/// STM_GETIMAGE。
const STM_GETIMAGE: u32 = 0x0173;
/// STM_SETIMAGE・STM_GETIMAGE の像の種類 IMAGE_BITMAP。
const IMAGE_BITMAP: u32 = 0;
/// SS_CENTERIMAGE。
const SS_CENTERIMAGE: u32 = 0x0200;
/// EM_SETBKGNDCOLOR。
const EM_SETBKGNDCOLOR: u32 = 0x0443;
/// PBM_SETPOS。
const PBM_SETPOS: u32 = 0x0402;
/// PBM_GETPOS。
const PBM_GETPOS: u32 = 0x0408;
/// コントロールの文字の長さの上限 (それを超える文字は読まない)。
const TEXT_LIMIT: usize = 0x7FFF;

/// コントロールの手続き (sakeuser32.dll の ControlProc)。
///
/// # 契約
/// - 拒む: コントロールでないウィンドウ、測っていないメッセージ、ボタンと文字の Static の他への NULL でない lParam の WM_GETDLGCODE、見えるコントロールの描き直し、
///   複数行の Edit の WM_SETTEXT、長すぎる文字なら `End`
/// - 後: 文字を替えて TRUE・文字を写して長さ・長さ・フォントを覚えて 0・覚えたフォント・ダイアログの符号・CB_ADDSTRING の位置と
///   CB_GETCOUNT の数・PBM_SETPOS の前の位置と PBM_GETPOS の位置・像の Static の STM_SETIMAGE の前の像と STM_GETIMAGE の像、WM_ENABLE・WM_CANCELMODE・WM_DESTROY・WM_NCDESTROY は 0、Edit への EM_EXLIMITTEXT・EM_SETBKGNDCOLOR は 0 @test(sake::guests dlgowner::the_default_host_matches_windows)
///   (コンボボックスの文字は中の Edit のもの) @test(sake::guests dialog::the_default_host_matches_windows)。文字の Static の WM_UAHDESTROYWINDOW・WM_DWMNCRENDERINGCHANGED は 0 @test(sake::guests ovlstatic::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn control_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let handle = hwnd;
    let Some(Role::Control(control)) = ctx.dll().window(hwnd.0).map(|window| &window.role) else {
        return Err(unsupported(API, User32Case::ControlProcOnOtherWindow));
    };
    let kind = control.kind.clone();
    let font = control.font;
    // 見えない親の子だけが受ける ([`hide::change`])。既定の処理は何もしない。
    if message.0 == hide::WM_SHOWWINDOW {
        return Ok(Reply::Return(0));
    }
    let is_button = kind.presses();
    let style = ctx.dll().window(hwnd.0).map(|window| window.style).absent(Absent::NotFound, 0);
    if let Kind::RichEdit { .. } = kind {
        return super::richedit::message(ctx, handle, message.0, wparam.0, lparam.0);
    }
    // コンボボックスの文字は中の Edit の文字 (Windows 実機 guest/dialog.golden の settext・gettext)。
    let text_owner = match kind {
        Kind::ComboBox { .. } => {
            if matches!(message.0, WM_SETTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_SETFONT) {
                ctx.dll().window(hwnd.0).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?
            } else {
                handle
            }
        }
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => handle,
    };
    // 文字を運ぶメッセージの文字種はウィンドウのもの (W 版のダイアログの中のコントロールは UTF-16。guest/dlgtextw.golden)。
    let encoding = ctx.dll().encoding(handle).ok_or(state("コントロールの文字種が無い"))?;
    match message.0 {
        WM_SETTEXT => {
            if matches!(kind, Kind::Edit { multiline: true, .. }) {
                return Err(unsupported(API, User32Case::EditSetText));
            }
            let shown = super::family::shown(ctx.dll(), handle);
            let plain = ctx.dll().window(handle.0).is_some_and(|window| paint::plain_edit(&kind, window.style, window.ex_style));
            if shown && !plain && !matches!(kind, Kind::ComboBox { .. } | Kind::Edit { in_combo: true, .. } | Kind::PushButton { .. }) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            // コンボボックスは中の Edit へそのまま送る (Windows 実機 guest/dlgfocus.golden)。
            if matches!(kind, Kind::ComboBox { .. }) {
                return super::api::send(ctx, text_owner, WM_SETTEXT, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result);
            }
            let title = match messages::message_text(ctx, API, encoding, lparam.0)? {
                Ok(title) => title,
                Err(reply) => return Ok(reply),
            };
            if let Kind::Edit { in_combo, .. } = kind {
                return edit::set_text(ctx, handle, title, in_combo);
            }
            ctx.dll_mut().windows.get_mut(text_owner).ok_or(state("文字を持つウィンドウが無い"))?.text = title;
            // 見える押しボタンは、すぐに二度描く (Windows 実機 guest/dlgstart.golden)。
            let mut steps = paint::repaint_steps(ctx.dll(), handle)?;
            steps.extend(steps.clone());
            let thread = ctx.at().thread;
            super::seq::run(ctx, thread, steps, super::seq::Done::Value(TRUE))
        }
        WM_GETTEXT => super::wintext::default_get_text(ctx, encoding, text_owner, wparam.0, lparam.0),
        WM_GETTEXTLENGTH => super::wintext::default_text_length(ctx, encoding, text_owner).map(Reply::Return),
        WM_SETFONT => {
            if lparam.0 != 0 && super::family::shown(ctx.dll(), handle) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            if kind.takes_font() {
                set_font(ctx, handle, wparam.0)?;
            }
            if let Kind::ComboBox { .. } = kind {
                set_font(ctx, text_owner, wparam.0)?;
            }
            Ok(Reply::Return(u32::from(matches!(kind, Kind::Edit { .. }))))
        }
        WM_GETFONT => Ok(Reply::Return(if kind.takes_font() { font } else { 0 })),
        WM_GETDLGCODE => {
            // ボタンと文字の Static は MSG を見ずに答える (guest/dlgspy.golden の down.last と down.wrap)。
            // 外の一行の Edit も、どのメッセージでも同じ符号を答える (guest/editline.golden の dlgcode)。
            let plain = ctx.dll().window(hwnd.0).is_some_and(|window| paint::plain_edit(&kind, window.style, window.ex_style));
            if lparam.0 != 0 && !is_button && !plain && !matches!(kind, Kind::TextStatic | Kind::MessageText) {
                return Err(unsupported(API, User32Case::DialogCodeWithMessage));
            }
            kind.dialog_code().map(Reply::Return).ok_or(unsupported(API, User32Case::UnmeasuredControlMessage))
        }
        WM_ENABLE | WM_CANCELMODE => {
            if message.0 == WM_CANCELMODE {
                if ctx.dll().desktop.capture == Some(handle) {
                    return Err(unsupported(API, User32Case::CancelModeWithCapture));
                }
                return Ok(Reply::Return(0));
            }
            enable::changed(ctx, handle, &kind, wparam.0 != 0)
        }
        super::seq::WM_IME_SETCONTEXT if matches!(kind, Kind::Edit { .. }) => focus::context(ctx, handle, wparam.0 != 0),
        focus::EM_SETSEL | edit::EM_GETSEL | edit::EM_GETLIMITTEXT | focus::EM_GETPASSWORDCHAR if matches!(kind, Kind::Edit { .. }) => edit::message(ctx, handle, message.0, wparam.0, lparam.0),
        edit::EM_GETMARGINS if matches!(kind, Kind::Edit { .. }) => typed::get_margins(ctx, handle),
        edit::EM_POSFROMCHAR if matches!(kind, Kind::Edit { .. }) => typed::position_of(ctx, handle, wparam.0),
        WM_DESTROY | WM_NCDESTROY | super::seq::WM_IME_SETCONTEXT => Ok(Reply::Return(0)),
        super::retrieve::WM_PAINT => paint::paint_message(ctx, handle),
        // 見えないコントロールの置き直し (プロパティシートの下のボタン) と、押しボタンの移動は、既定の処理が受ける (guest/sheetpage.golden・
        // guest/movebutton.golden)。
        super::input::WM_WINDOWPOSCHANGING | super::input::WM_WINDOWPOSCHANGED | super::api::WM_NCCALCSIZE | super::api::WM_MOVE | super::api::WM_SIZE if matches!(kind, Kind::PushButton { .. }) || !super::family::shown(ctx.dll(), handle) => {
            super::defproc::def_window_proc_a(ctx, (hwnd, message, wparam, lparam))
        }
        // ボタンはマウスを受け、文字と組の枠は下のウィンドウへ通す (Windows 実機 guest/dxclick.golden)。
        super::retrieve::WM_NCHITTEST if kind.mouse(style) == Mouse::Takes => Ok(Reply::Return(super::retrieve::HTCLIENT)),
        super::retrieve::WM_NCHITTEST if kind.mouse(style) == Mouse::Through => Ok(Reply::Return(super::hit::HTTRANSPARENT)),
        // カーソルと活性の問いは既定の処理が親へ渡す (guest/ctlinput.golden・guest/dxclick.golden)。WM_PAINT の始めに受ける
        // WM_NCPAINT も既定の処理へ (guest/sheetshow.golden)。
        super::retrieve::WM_SETCURSOR | super::retrieve::WM_MOUSEACTIVATE | super::defproc::WM_NCPAINT => super::defproc::def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        // ボタンの背景は描くときに全て塗るので、消したと答えるだけ (guest/dlgspy.golden の 0x14 の答え 1)。
        super::defproc::WM_ERASEBKGND if is_button => Ok(Reply::Return(TRUE)),
        button::WM_CAPTURECHANGED | button::BM_SETDONTCLICK if is_button => Ok(Reply::Return(0)),
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS | button::BM_GETCHECK | button::BM_SETCHECK | button::BM_CLICK | button::BM_GETSTATE | button::BM_SETSTATE | button::BM_SETSTYLE
        | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | button::WM_LBUTTONDBLCLK | super::input::WM_KEYDOWN | super::input::WM_KEYUP
            if is_button =>
        {
            button::message(ctx, handle, message.0, (wparam.0, lparam.0))
        }
        // 親の無い Static だけが受ける (Windows 実機 guest/ovlstatic.golden: どちらも 0 を返し、最後のエラーを変えない)。文字の Static は
        // チェックの問いと指定にも 0 を返す (Windows 実機 guest/dlgitem.golden の is.label・check)。
        super::api::WM_UAHDESTROYWINDOW | super::defproc::WM_DWMNCRENDERINGCHANGED | button::BM_GETCHECK | button::BM_SETCHECK if matches!(kind, Kind::TextStatic | Kind::MessageText) => Ok(Reply::Return(0)),
        // RICHEDIT だけのメッセージは Edit では何もせず 0 (Windows 実機 guest/dlgowner.golden の edit.exlimit・edit.background)。キーを離した
        // ときと捕まえを失ったときも 0 (guest/editline.golden)。
        super::richedit::EM_EXLIMITTEXT | EM_SETBKGNDCOLOR | super::input::WM_KEYUP | button::WM_CAPTURECHANGED if matches!(kind, Kind::Edit { .. }) => Ok(Reply::Return(0)),
        // 壊す子 (Windows 実機 guest/editchild.golden の destroy.edit・guest/bootdlg.golden の click: 最後のエラーを変えない)。
        super::api::WM_UAHDESTROYWINDOW if matches!(kind, Kind::Edit { .. } | Kind::PushButton { .. } | Kind::CheckBox { .. }) => Ok(Reply::Return(0)),
        combo::CB_ADDSTRING | combo::CB_GETCOUNT | combo::CB_GETCURSEL | combo::CB_GETLBTEXT | combo::CB_GETLBTEXTLEN | combo::CB_SETCURSEL if matches!(kind, Kind::ComboBox { .. }) => {
            combo::message(ctx, handle, message.0, wparam.0, lparam.0)
        }
        // 中の Edit の色の問いは、コンボボックスが親へ渡す (Windows 実機 guest/dxmenu.golden: ダイアログに中の Edit のハンドルで届く)。
        super::defproc::WM_CTLCOLOREDIT | super::defproc::WM_CTLCOLORSTATIC if matches!(kind, Kind::ComboBox { .. }) => {
            let parent = ctx.dll().parent_of(handle).ok_or(state("コンボボックスの親が無い"))?;
            super::api::send(ctx, parent, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result)
        }
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS if matches!(kind, Kind::Edit { multiline: false, .. }) => focus::edit(ctx, handle, message.0),
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS | super::accel::WM_COMMAND | super::input::WM_LBUTTONUP | focus::CB_KILLCOMBOFOCUS if matches!(kind, Kind::ComboBox { .. }) => {
            focus::combo(ctx, handle, message.0, wparam.0, lparam.0)
        }
        super::input::api::WM_CHAR if matches!(kind, Kind::Edit { .. }) => typed::char_message(ctx, handle, wparam.0),
        super::input::WM_KEYDOWN if matches!(kind, Kind::Edit { .. }) => typed::key_down(ctx, handle, wparam.0),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP if matches!(kind, Kind::Edit { .. }) => typed::mouse(ctx, handle, message.0, wparam.0, lparam.0),
        PBM_SETPOS | PBM_GETPOS if matches!(kind, Kind::Progress { .. }) => messages::progress_message(ctx, handle, message.0, wparam.0),
        number if let Kind::ThemedProgress { bar } = &kind && crate::derived::progress::handles(number) => crate::derived::progress::message(ctx, handle, **bar, [number, wparam.0, lparam.0]),
        STM_SETIMAGE | STM_GETIMAGE if matches!(kind, Kind::ImageStatic { .. }) => messages::static_image(ctx, handle, message.0, wparam.0, lparam.0),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

mod created;
pub(super) mod caret;
pub(super) mod button;
pub(super) mod edit;
pub(super) mod child;
pub(super) mod combo;
pub(super) mod typed;
mod enable;
pub(super) mod focus;
pub(super) mod hide;
pub(super) mod look;
pub(super) mod messages;
pub(super) mod paint;
pub(super) mod order;
mod own;
pub use self::own::OwnControl;
pub(super) use self::own::{own_control, own_dialog, send_dialog};
pub(super) mod remove;
mod owned;
pub(super) use self::owned::edits_text;
pub(super) use self::owned::set_font;

mod system;
pub use self::system::SystemClass;
pub(super) use self::system::ensure_class;
mod top;
pub(super) use self::top::create_top_static;

#[cfg(kani)]
mod proofs;
