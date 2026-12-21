//! システムのコントロール (Static・Button・Edit・ComboBox と comctl32 の msctls_progress32) と、ダイアログのクラス #32770。
//!
//! コントロールの手続きはホストの [`control_proc`] (sake.dll の ControlProc の入口) で、ダイアログの手続きは user32 の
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

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Dll, TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::callback::{Arg, Then};
use crate::win::{Reply, state};
use super::dialog::template::ItemClass;
use super::{Class, ClassEncoding, Hwnd, Role};
use combo::List;

/// コントロールの手続きの名前 (sake.dll の表の行、win/crt/userland.rs)。
const CONTROL_PROC: &str = "ControlProc";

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
const SS_TYPEMASK: u32 = 0x1F;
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
/// SS_ETCHEDHORZ。
const SS_ETCHEDHORZ: u32 = 0x10;
/// SS_ETCHEDVERT。
const SS_ETCHEDVERT: u32 = 0x11;
/// SS_ETCHEDFRAME。
const SS_ETCHEDFRAME: u32 = 0x12;
/// SS_SUNKEN。
const SS_SUNKEN: u32 = 0x1000;
/// 測った Static の旗 (SS_NOPREFIX・SS_NOTIFY・SS_CENTERIMAGE・SS_SUNKEN)。
const STATIC_FLAGS: u32 = 0x0380 | SS_SUNKEN;
/// SS_NOPREFIX。
const SS_NOPREFIX: u32 = 0x0080;
/// SS_REALSIZEIMAGE (測ったのは像の Static だけ、guest/dialog.golden の edge 0xd6)。
const SS_REALSIZEIMAGE: u32 = 0x0800;
/// 刻んだ線の太さ (WS_EX_STATICEDGE の二つ分)。
pub(super) const ETCHED_THICKNESS: i32 = 2;
/// BS_PUSHBUTTON。
const BS_PUSHBUTTON: u32 = 0x00;
/// BS_DEFPUSHBUTTON。
const BS_DEFPUSHBUTTON: u32 = 0x01;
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
pub(super) const SM_CXVSCROLL: i32 = 17;
/// コンボボックスの高さの、フォントの tmHeight に足す数。
pub(super) const COMBO_EXTRA_HEIGHT: i32 = 8;

/// 手続きがホストのシステムのクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemClass {
    /// #32770。
    Dialog,
    /// Button。
    Button,
    /// Edit。
    Edit,
    /// Static。
    Static,
    /// ComboBox。
    ComboBox,
    /// msctls_progress32 (comctl32)。
    Progress,
    /// RICHEDIT (riched32 の RichEdit 1.0、[`super::richedit`])。
    RichEdit,
    /// RichEdit20A (riched32 が一緒に読み込む riched20、[`super::richedit`])。
    RichEdit20A,
}

impl SystemClass {
    /// クラスの名前 (Windows の GetClassNameA の綴り)。
    ///
    /// # 契約
    /// - 後: Windows 実機 (guest/dialog.golden の class) の綴り @test(sake::guests dialog::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> &[u8])]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Dialog => b"#32770",
            Self::Button => b"Button",
            Self::Edit => b"Edit",
            Self::Static => b"Static",
            Self::ComboBox => b"ComboBox",
            Self::Progress => b"msctls_progress32",
            Self::RichEdit => b"RICHEDIT",
            Self::RichEdit20A => b"RichEdit20A",
        }
    }

    /// クラスのアトム (ゲストのクラスの 0xC000 からの番号と重ならない。#32770 は名前の通り 32770)。DLL が登録する大域の
    /// クラス (RICHEDIT・RichEdit20A) はゲストのクラスと同じアトムの表から登録したときに取るので `None`。
    ///
    /// # 契約
    /// - 拒む: DLL のクラスは `None`
    /// - 後: user32 のクラスは 0xC000 より小さい、クラスごとに違う番号 @kani(user_system_class_atoms_differ)
    ///
    /// 篩型で絞らない: アトムは表の定数 (証明 user_system_class_atoms_differ が範囲を確かめる)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<u16>)]
    pub const fn atom(self) -> Option<u16> {
        match self {
            Self::Dialog => Some(0x8002),
            Self::Button => Some(0x8080),
            Self::Edit => Some(0x8081),
            Self::Static => Some(0x8082),
            Self::ComboBox => Some(0x8085),
            Self::Progress => Some(0x80A0),
            Self::RichEdit | Self::RichEdit20A => None,
        }
    }

    /// ウィンドウごとの追加のバイト数 (ダイアログは DLGWINDOWEXTRA。user32 のコントロールは読ませない)。
    ///
    /// # 契約
    /// - 後: ダイアログは 30 (DWLP_MSGRESULT・DWLP_DLGPROC・DWLP_USER の 3 語と Windows の内部の欄)、RICHEDIT・RichEdit20A は 4 (guest/richedit.golden の window_extra)、他は 0 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 表の定数を返すだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn window_extra(self) -> u32 {
        match self {
            Self::Dialog => 30,
            Self::RichEdit | Self::RichEdit20A => 4,
            Self::Button | Self::Edit | Self::Static | Self::ComboBox | Self::Progress => 0,
        }
    }
}

/// クラス `class` を (無ければ) 登録し、(アトム、手続きの番地) を返す。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: クラスの表にシステムのクラスがあり、そのアトムと手続きの番地 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<User>, SystemClass) -> Result<(u16, u32), End>)]
pub(super) fn ensure_class(ctx: &mut Ctx<'_, '_, User>, class: SystemClass) -> Result<(u16, u32), End> {
    let key = super::class_key(class.name());
    let found = match class.atom() {
        Some(atom) => ctx.dll().classes.contains_key(&atom).then_some(atom),
        None => ctx.dll().find_class(&key, 0),
    };
    if let Some(atom) = found {
        let entry = ctx.dll().classes.get(&atom).ok_or(state("システムのクラスが無い"))?;
        return Ok((atom, entry.proc_addr));
    }
    let proc_addr = match class {
        SystemClass::Dialog => super::needs::api_gate(ctx, Dll::User32, "DefDlgProcA")?,
        SystemClass::Button | SystemClass::Edit | SystemClass::Static | SystemClass::ComboBox | SystemClass::Progress | SystemClass::RichEdit | SystemClass::RichEdit20A => {
            super::needs::api_gate(ctx, Dll::Sake, CONTROL_PROC)?
        }
    };
    let atom = match class.atom() {
        Some(atom) => atom,
        None => ctx.dll_mut().take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?,
    };
    let (style, background) = match class {
        SystemClass::RichEdit | SystemClass::RichEdit20A => (super::richedit::CLASS_STYLE, super::richedit::CLASS_BACKGROUND),
        SystemClass::Dialog | SystemClass::Button | SystemClass::Edit | SystemClass::Static | SystemClass::ComboBox | SystemClass::Progress => (0, 0),
    };
    let entry = Class {
        encoding: ClassEncoding::Ansi, key, name: class.name().to_vec(), atom, instance: 0, proc_addr,
        style, window_extra: class.window_extra(), icon: 0, icon_small: 0, icon_replaced: false, background, cursor: 0, menu_name: None, windows: 0,
    };
    ctx.dll_mut().classes.insert(atom, entry);
    Ok((atom, proc_addr))
}

/// 手続きが ControlProc の入口のままのコントロール。作れるのは [`own_control`] だけなので、これへ送るメッセージは
/// 必ず [`control_proc`] が受ける (sake-lint user-default が、`send_control(`・`Send::control(` で送る番号を
/// [`control_proc`] の腕と照らす)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnControl(Hwnd);

/// 手続きが DefDlgProcA の入口のままのダイアログ。作れるのは [`own_dialog`] だけなので、これへ送るメッセージは
/// ダイアログの手続きの後に必ず DefDlgProcA の既定の処理 (`dialog::default`) が受ける (sake-lint user-default が、
/// `send_dialog(` で送る番号を `dialog::default` の腕と照らす)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnDialog(Hwnd);

impl OwnControl {
    /// ウィンドウの番号。
    ///
    /// # 契約
    /// - 後: [`own_control`] が確かめたウィンドウ @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(self) -> Hwnd {
        self.0
    }
}

impl OwnDialog {
    /// ウィンドウの番号。
    ///
    /// # 契約
    /// - 後: [`own_dialog`] が確かめたウィンドウ @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(self) -> Hwnd {
        self.0
    }
}

/// ウィンドウ `hwnd` がコントロールで、手続きが ControlProc の入口のままなら、その証。
///
/// # 契約
/// - 拒む: [`super::needs::api_gate`] の拒むもの
/// - 後: 在るコントロールの手続きが ControlProc の入口なら `Some`、他 (ゲストが手続きを差し替えた、コントロールでない、無い) は `None` @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Option<OwnControl>, End>)]
pub(super) fn own_control(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<OwnControl>, End> {
    let gate = super::needs::api_gate(ctx, Dll::Sake, CONTROL_PROC)?;
    let own = ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Control(_)) && window.proc_addr == gate);
    Ok(own.then_some(OwnControl(hwnd)))
}

/// ウィンドウ `hwnd` がダイアログで、手続きが DefDlgProcA の入口のままなら、その証。
///
/// # 契約
/// - 拒む: [`super::needs::api_gate`] の拒むもの
/// - 後: 在るダイアログの手続きが DefDlgProcA の入口なら `Some`、他 (ゲストが手続きを差し替えた、ダイアログでない、無い) は `None` @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Option<OwnDialog>, End>)]
pub(super) fn own_dialog(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<OwnDialog>, End> {
    let gate = super::needs::api_gate(ctx, Dll::User32, "DefDlgProcA")?;
    let own = ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Dialog(_)) && window.proc_addr == gate);
    Ok(own.then_some(OwnDialog(hwnd)))
}

/// ダイアログ `dialog` の手続き (DefDlgProcA の入口) を呼ぶ。
///
/// # 契約
/// - 拒む: [`super::api::send`] の拒むもの
/// - 後: DefDlgProcA を (hwnd, message, wparam, lparam) で呼び、戻れば `then` へ続ける答え @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&Ctx<User>, OwnDialog, u32, u32, u32, Then) -> Result<Reply, End>)]
pub(super) fn send_dialog(ctx: &Ctx<'_, '_, User>, dialog: OwnDialog, message: u32, wparam: u32, lparam: u32, then: Then) -> Result<Reply, End> {
    super::api::send(ctx, dialog.hwnd(), message, Arg::Value(wparam), Arg::Value(lparam), then)
}

/// コントロールの種類ごとの状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 文字の Static (SS_LEFT・SS_CENTER・SS_RIGHT)。
    TextStatic,
    /// 像の Static (作るときは SS_BITMAP の像の無いもの)。
    ImageStatic {
        /// STM_SETIMAGE で替えたビットマップ (0 は無い)。
        image: u32,
    },
    /// 刻んだ線の Static (SS_ETCHEDHORZ・SS_ETCHEDVERT)。
    EtchedStatic {
        /// 縦の線 (SS_ETCHEDVERT) か。
        vertical: bool,
    },
    /// 枠の Static (SS_ETCHEDFRAME・SS_GRAYFRAME)。
    FrameStatic,
    /// 押しボタン。
    PushButton {
        /// 既定の押しボタン (BS_DEFPUSHBUTTON) か。
        default: bool,
        /// 押されて見えるか (BST_PUSHED)。
        pressed: bool,
    },
    /// 自分で印を替えるチェック ボックス (BS_AUTOCHECKBOX)。
    CheckBox {
        /// 印があるか (BST_CHECKED)。
        checked: bool,
        /// 押されて見えるか (BST_PUSHED)。
        pressed: bool,
    },
    /// 組の枠 (BS_GROUPBOX)。
    GroupBox,
    /// Edit。
    Edit {
        /// 複数行 (ES_MULTILINE) か。
        multiline: bool,
        /// コンボボックスの中の Edit か。
        in_combo: bool,
    },
    /// CBS_DROPDOWN の ComboBox。
    ComboBox {
        /// 一覧。
        list: List,
        /// 開いた一覧の高さ (画素)。
        dropped: i32,
    },
    /// msctls_progress32。
    Progress {
        /// 範囲の下端。
        low: i32,
        /// 範囲の上端。
        high: i32,
        /// 位置。
        pos: i32,
    },
    /// RICHEDIT ([`super::richedit`])。
    RichEdit {
        /// 文字の数の上限 (EM_GETLIMITTEXT の答え)。
        limit: u32,
    },
}

/// コントロールの状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    /// 種類。
    pub kind: Kind,
    /// WM_SETFONT で覚えたフォント (0 は無い)。
    pub font: u32,
}

impl Kind {
    /// WM_SETFONT を覚えるか (像と刻んだ線と枠の Static は覚えない。Windows 実機 guest/dialog.golden の font。RICHEDIT の
    /// WM_GETFONT は WM_SETFONT の後も 0、guest/richedit.golden の rich.font_is_dialog)。
    ///
    /// # 契約
    /// - 後: 像・刻んだ線・枠の Static と RICHEDIT は偽、他は真 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn takes_font(&self) -> bool {
        !matches!(self, Self::ImageStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::RichEdit { .. })
    }

    /// ダイアログの子として作ったときに残る最後のエラー (Windows 実機 guest/oncedialog.golden の子の種類ごとのダイアログ:
    /// 進み具合の棒 (comctl32) だけが ERROR_INVALID_HANDLE を残し、他は変えない。guest/richedit.golden の create: RICHEDIT は
    /// ERROR_ACCESS_DENIED を残す)。
    ///
    /// # 契約
    /// - 拒む: 進み具合の棒と RICHEDIT の他は `None` (最後のエラーを変えない) @test(sake::guests oncedialog::the_default_host_matches_windows)
    /// - 後: 進み具合の棒は ERROR_INVALID_HANDLE、RICHEDIT は ERROR_ACCESS_DENIED @test(sake::guests oncedialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn created_error(&self) -> Option<crate::win::error::WinError> {
        match self {
            Self::Progress { .. } => Some(crate::win::error::WinError::INVALID_HANDLE),
            Self::RichEdit { .. } => Some(crate::win::error::WinError::ACCESS_DENIED),
            Self::TextStatic | Self::ImageStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::PushButton { .. } | Self::CheckBox { .. } | Self::GroupBox | Self::Edit { .. } | Self::ComboBox { .. } => None,
        }
    }

    /// ダイアログの子として作ると済む、プロセスで一度だけの準備 (Windows 実機 guest/dlgfirst.golden・dlgcombo.golden・
    /// dlgrich.golden・oncedialog.golden)。
    ///
    /// # 契約
    /// - 後: 進み具合の棒は最初の SM_CXSIZE と最初のダイアログの準備、コンボボックスと RICHEDIT は最初の SM_CXSIZE の準備、他は無し @test(sake::guests dlgrich::the_default_host_matches_windows) @test(sake::guests dlgfirst::the_default_host_matches_windows) @test(sake::guests dlgcombo::the_default_host_matches_windows) @test(sake::guests oncedialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn prepares(&self) -> super::frame::dialog::Prepares {
        match self {
            Self::Progress { .. } => super::frame::dialog::Prepares::SizeAndDialog,
            Self::ComboBox { .. } | Self::RichEdit { .. } => super::frame::dialog::Prepares::Size,
            Self::TextStatic | Self::ImageStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::PushButton { .. } | Self::CheckBox { .. } | Self::GroupBox | Self::Edit { .. } => super::frame::dialog::Prepares::Nothing,
        }
    }

    /// WM_GETDLGCODE の答え (lParam が NULL のとき)。
    ///
    /// # 契約
    /// - 拒む: 測っていない RICHEDIT は `None`
    /// - 後: Windows 実機 (guest/dialog.golden の code) の値 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_dialog_codes)
    ///
    /// 篩型で絞らない: 表の定数を返すだけ (証明 user_control_dialog_codes)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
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
            Self::TextStatic | Self::ImageStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::GroupBox => DLGC_STATIC,
            Self::PushButton { default: true, .. } => DLGC_BUTTON | DLGC_DEFPUSHBUTTON,
            Self::PushButton { default: false, .. } => DLGC_BUTTON | DLGC_UNDEFPUSHBUTTON,
            Self::CheckBox { .. } => DLGC_BUTTON,
            Self::Edit { multiline: true, .. } => DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS | DLGC_WANTALLKEYS,
            Self::Edit { multiline: false, .. } => DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS,
            Self::ComboBox { .. } => DLGC_WANTCHARS | DLGC_WANTARROWS,
            Self::Progress { .. } => 0,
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

/// テンプレートの項目 (クラス `class`・様式 `style`・拡張の様式 `ex_style`・文字が空か `blank`) から作るコントロールの形。
/// `comctl32` は comctl32 を読み込んだか (msctls_progress32 のクラスがあるか)。
///
/// # 契約
/// - 拒む: 測っていないクラス・様式・拡張の様式、文字のある像の Static、comctl32 の無い msctls_progress32 ならその場合
/// - 後: Windows 実機 (guest/dialog.golden) の様式の変わり方と種類 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_plan_keeps_the_child_bits)
///
/// 篩型で絞らない: 様式はゲストの値で u32 の全ての値をとる
#[flux_rs::spec(fn(&ItemClass, u32, u32, bool, bool) -> Result<Plan, User32Case>)]
pub fn plan(class: &ItemClass, style: u32, ex_style: u32, blank: bool, comctl32: bool) -> Result<Plan, User32Case> {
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
                SS_ETCHEDFRAME | SS_GRAYFRAME => (Kind::FrameStatic, sunken),
                _ => return Err(User32Case::UnmeasuredControlStyle),
            };
            Ok(Plan { class: SystemClass::Static, style, ex_style: ex_style | edge, kind })
        }
        ItemClass::Button => {
            if upper & !COMMON != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let kind = match body {
                BS_PUSHBUTTON => Kind::PushButton { default: false, pressed: false },
                BS_DEFPUSHBUTTON => Kind::PushButton { default: true, pressed: false },
                BS_AUTOCHECKBOX => Kind::CheckBox { checked: false, pressed: false },
                BS_GROUPBOX => Kind::GroupBox,
                _ => return Err(User32Case::UnmeasuredControlStyle),
            };
            Ok(Plan { class: SystemClass::Button, style, ex_style, kind })
        }
        ItemClass::Edit => {
            if upper & !COMMON != 0 || body & !EDIT_STYLES != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            Ok(Plan { class: SystemClass::Edit, style, ex_style, kind: Kind::Edit { multiline: body & ES_MULTILINE != 0, in_combo: false } })
        }
        ItemClass::ComboBox => {
            if upper & !(COMMON | WS_VSCROLL) != 0 || ex_style != 0 || body & !(CBS_DROPDOWN | CBS_AUTOHSCROLL | CBS_SORT) != 0 || body & 0x3 != CBS_DROPDOWN {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let style = (style & !WS_VSCROLL) | CBS_HASSTRINGS;
            Ok(Plan { class: SystemClass::ComboBox, style, ex_style, kind: Kind::ComboBox { list: List::new(style & CBS_SORT != 0), dropped: 0 } })
        }
        ItemClass::Named(name) if *name == PROGRESS_CLASS.encode_utf16().collect::<Vec<u16>>() => {
            if !comctl32 {
                return Err(User32Case::ProgressWithoutComctl32);
            }
            if upper & !COMMON != 0 || body & !PBS_SMOOTH != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let ex_style = (ex_style & !(WS_EX_CLIENTEDGE | WS_EX_WINDOWEDGE)) | WS_EX_STATICEDGE;
            Ok(Plan { class: SystemClass::Progress, style, ex_style, kind: Kind::Progress { low: 0, high: 100, pos: 0 } })
        }
        ItemClass::ListBox | ItemClass::ScrollBar | ItemClass::Named(_) => Err(User32Case::UnmeasuredControlClass),
    }
}

/// 種類 `kind` のコントロールの、テンプレートから求めた大きさ (`cx`, `cy`) を作った後の大きさにする。
///
/// # 契約
/// - 後: 横の刻んだ線は (`cx` - 2, 2)、縦の刻んだ線は (2, `cy` - 2)、他はそのまま (Windows 実機 guest/dialog.golden の edge) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_etched_size)
///
/// 篩型で絞らない: 大きさはどの値でも (飽和して減らす)
#[flux_rs::spec(fn(&Kind, i32, i32) -> (i32, i32))]
#[must_use]
pub const fn created_size(kind: &Kind, cx: i32, cy: i32) -> (i32, i32) {
    match kind {
        Kind::EtchedStatic { vertical: false } => (cx.saturating_sub(ETCHED_THICKNESS), ETCHED_THICKNESS),
        Kind::EtchedStatic { vertical: true } => (ETCHED_THICKNESS, cy.saturating_sub(ETCHED_THICKNESS)),
        Kind::TextStatic | Kind::ImageStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } => (cx, cy),
    }
}

/// msctls_progress32 の名前 (小文字。名前は大文字と小文字を区別しない)。
const PROGRESS_CLASS: &str = "msctls_progress32";

/// 名前で書いた項目のクラスを、システムのクラスの名前 (大文字と小文字を区別しない) なら番号のクラスにする。
///
/// # 契約
/// - 後: Button・Edit・Static・ListBox・ScrollBar・ComboBox の名前は番号のクラス、他は ASCII を小文字にした名前 @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[u16]) -> ItemClass)]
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
///
/// 篩型で絞らない: 様式はどの値でも (ビットを選ぶだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> u32)]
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
const WM_GETDLGCODE: u32 = 0x0087;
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

/// コントロールの文字 (WM_SETTEXT の lParam、作るときの題名) をゲストの `addr` から読む。NULL は空の文字。
///
/// # 契約
/// - 拒む: TEXT_LIMIT より長い文字なら `End`
/// - 後: 終わりの 0 の前までのバイト。NULL なら空。読めなければ呼んだ位置の access violation の答え
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn control_text(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    if addr == 0 {
        return Ok(Ok(Vec::new()));
    }
    let at = ctx.at();
    abi::read_name(ctx.core().process, ctx.env(), Va::new(addr), TEXT_LIMIT, unsupported(api, User32Case::ControlTextTooLong)).or_raise(at)
}

/// 範囲 `low`..=`high` に収めた位置 (逆さの範囲は `low` 側を優先する)。
///
/// # 契約
/// - 後: `low` 以上 `high` 以下に収めた `pos` (`high` < `low` なら `low`) @kani(user_progress_clamp_in_range)
///
/// 篩型で絞らない: 位置はどの値でも (収めるだけ)
#[flux_rs::spec(fn(i32, i32, i32) -> i32)]
#[must_use]
pub const fn clamp(pos: i32, low: i32, high: i32) -> i32 {
    if pos > high {
        if high < low { low } else { high }
    } else if pos < low {
        low
    } else {
        pos
    }
}

/// コントロールの手続き (sake.dll の ControlProc)。
///
/// # 契約
/// - 拒む: コントロールでないウィンドウ、測っていないメッセージ、NULL でない lParam の WM_GETDLGCODE、見えるコントロールの描き直し、
///   コンボボックスの外の Edit の WM_SETTEXT、長すぎる文字なら `End`
/// - 後: 文字を替えて TRUE・文字を写して長さ・長さ・フォントを覚えて 0・覚えたフォント・ダイアログの符号・CB_ADDSTRING の位置と
///   CB_GETCOUNT の数・PBM_SETPOS の前の位置と PBM_GETPOS の位置・像の Static の STM_SETIMAGE の前の像と STM_GETIMAGE の像、WM_ENABLE・WM_CANCELMODE・WM_DESTROY・WM_NCDESTROY は 0、Edit への EM_EXLIMITTEXT・EM_SETBKGNDCOLOR は 0 @test(sake::guests dlgowner::the_default_host_matches_windows)
///   (コンボボックスの文字は中の Edit のもの) @test(sake::guests dialog::the_default_host_matches_windows)。文字の Static の WM_UAHDESTROYWINDOW・WM_DWMNCRENDERINGCHANGED は 0 @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn control_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let handle = Hwnd(hwnd);
    let Some(Role::Control(control)) = ctx.dll().window(hwnd).map(|window| &window.role) else {
        return Err(unsupported(API, User32Case::ControlProcOnOtherWindow));
    };
    let kind = control.kind.clone();
    let font = control.font;
    if let Kind::RichEdit { .. } = kind {
        return super::richedit::message(ctx, handle, message, wparam, lparam);
    }
    // コンボボックスの文字は中の Edit の文字 (Windows 実機 guest/dialog.golden の settext・gettext)。
    let text_owner = match kind {
        Kind::ComboBox { .. } => {
            if matches!(message, WM_SETTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_SETFONT) {
                ctx.dll().window(hwnd).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?
            } else {
                handle
            }
        }
        Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } => handle,
    };
    match message {
        WM_SETTEXT => {
            if matches!(kind, Kind::Edit { in_combo: false, .. }) {
                return Err(unsupported(API, User32Case::EditSetText));
            }
            if super::family::shown(ctx.dll(), handle) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            let text = match control_text(ctx, API, lparam)? {
                Ok(text) => text,
                Err(reply) => return Ok(reply),
            };
            ctx.dll_mut().windows.get_mut(&text_owner).ok_or(state("文字を持つウィンドウが無い"))?.text = text;
            Ok(Reply::Return(TRUE))
        }
        WM_GETTEXT => super::wintext::default_get_text(ctx, text_owner, wparam, lparam),
        WM_GETTEXTLENGTH => Ok(Reply::Return(super::wintext::default_text_length(ctx, text_owner))),
        WM_SETFONT => {
            if lparam != 0 && super::family::shown(ctx.dll(), handle) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            if kind.takes_font() {
                set_font(ctx, handle, wparam)?;
            }
            if let Kind::ComboBox { .. } = kind {
                set_font(ctx, text_owner, wparam)?;
            }
            Ok(Reply::Return(0))
        }
        WM_GETFONT => Ok(Reply::Return(if kind.takes_font() { font } else { 0 })),
        WM_GETDLGCODE => {
            if lparam != 0 {
                return Err(unsupported(API, User32Case::DialogCodeWithMessage));
            }
            kind.dialog_code().map(Reply::Return).ok_or(unsupported(API, User32Case::UnmeasuredControlMessage))
        }
        WM_ENABLE | WM_CANCELMODE => {
            if super::family::shown(ctx.dll(), handle) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            // コンボボックスは中の Edit も一緒に止める (Windows 実機 guest/dxmenu.golden: 止めたコンボボックスの Edit は WM_CTLCOLORSTATIC を送る)。
            if message == WM_ENABLE && matches!(kind, Kind::ComboBox { .. }) {
                let edit = ctx.dll().window(hwnd).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?;
                let edit = ctx.dll_mut().windows.get_mut(&edit).ok_or(state("コンボボックスの中の Edit が無い"))?;
                edit.style = super::family::disabled_style(edit.style, wparam == 0);
            }
            Ok(Reply::Return(0))
        }
        WM_DESTROY | WM_NCDESTROY => Ok(Reply::Return(0)),
        // 親の無い Static だけが受ける (Windows 実機 guest/ovlstatic.golden: どちらも 0 を返し、最後のエラーを変えない)。
        super::api::WM_UAHDESTROYWINDOW | super::defproc::WM_DWMNCRENDERINGCHANGED if matches!(kind, Kind::TextStatic) => Ok(Reply::Return(0)),
        // RICHEDIT だけのメッセージは Edit では何もせず 0 (Windows 実機 guest/dlgowner.golden の edit.exlimit・edit.background)。
        super::richedit::EM_EXLIMITTEXT | EM_SETBKGNDCOLOR if matches!(kind, Kind::Edit { .. }) => Ok(Reply::Return(0)),
        combo::CB_ADDSTRING | combo::CB_GETCOUNT | combo::CB_GETCURSEL | combo::CB_GETLBTEXT | combo::CB_GETLBTEXTLEN | combo::CB_SETCURSEL if matches!(kind, Kind::ComboBox { .. }) => {
            combo::message(ctx, handle, message, wparam, lparam)
        }
        super::retrieve::WM_PAINT => repaint::paint_message(ctx, handle),
        // 中の Edit の色の問いは、コンボボックスが親へ渡す (Windows 実機 guest/dxmenu.golden: ダイアログに中の Edit のハンドルで届く)。
        repaint::WM_CTLCOLOREDIT | repaint::WM_CTLCOLORSTATIC if matches!(kind, Kind::ComboBox { .. }) => {
            let parent = ctx.dll().parent_of(handle).ok_or(state("コンボボックスの親が無い"))?;
            super::api::send(ctx, parent, message, Arg::Value(wparam), Arg::Value(lparam), Then::Result)
        }
        super::seq::WM_SETFOCUS if matches!(kind, Kind::PushButton { .. } | Kind::CheckBox { .. }) => repaint::focus_gained(ctx, handle),
        super::seq::WM_KILLFOCUS if matches!(kind, Kind::PushButton { .. } | Kind::CheckBox { .. }) => repaint::focus_lost(ctx, handle),
        super::seq::WM_IME_SETCONTEXT => Ok(Reply::Return(0)),
        // ボタンはマウスを受け、文字と組の枠は下のウィンドウへ通す。活性化とカーソルの問いは親へ渡る (Windows 実機 guest/dxclick.golden)。
        super::retrieve::WM_NCHITTEST if matches!(kind, Kind::PushButton { .. } | Kind::CheckBox { .. }) => Ok(Reply::Return(super::retrieve::HTCLIENT)),
        super::retrieve::WM_NCHITTEST if matches!(kind, Kind::TextStatic | Kind::GroupBox) => Ok(Reply::Return(super::hit::HTTRANSPARENT)),
        super::retrieve::WM_MOUSEACTIVATE | super::retrieve::WM_SETCURSOR => super::defproc::def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        button::BM_GETCHECK | button::BM_SETCHECK | button::BM_GETSTATE | super::input::WM_LBUTTONDOWN | super::input::WM_LBUTTONUP | super::input::WM_MOUSEMOVE
            if matches!(kind, Kind::PushButton { .. } | Kind::CheckBox { .. }) =>
        {
            button::message(ctx, handle, message, wparam, lparam)
        }
        PBM_SETPOS | PBM_GETPOS if matches!(kind, Kind::Progress { .. }) => messages::progress_message(ctx, handle, message, wparam),
        STM_SETIMAGE | STM_GETIMAGE if matches!(kind, Kind::ImageStatic { .. }) => messages::static_image(ctx, handle, message, wparam, lparam),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// コントロールのフォントを覚える。
///
/// # 契約
/// - 拒む: コントロールでなければ内部の不変条件の違反
/// - 後: コントロールのフォントが `font`
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: フォントのハンドルはどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<(), End>)]
fn set_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<(), End> {
    if !ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Control(_))) {
        return Err(state("フォントを覚えるコントロールが無い"));
    }
    if let Some(Role::Control(control)) = ctx.dll_mut().windows.get_mut(&hwnd).map(|window| &mut window.role) {
        control.font = font;
    }
    Ok(())
}

/// ウィンドウの役 `role` が文字を自分で持つ Edit の仲間 (Edit・ComboBox・RICHEDIT) か。
///
/// # 契約
/// - 拒む: 他の役なら偽
/// - 後: Edit・ComboBox・RICHEDIT のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
#[must_use]
pub(super) const fn edits_text(role: &Role) -> bool {
    matches!(role, Role::Control(Control { kind: Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::RichEdit { .. }, .. }))
}

impl User {
    /// ウィンドウ `hwnd` がスレッド `thread` の作った生きた Edit のコントロール (ComboBox の中の Edit を含む) か。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウ、他のスレッドのウィンドウ、作成か破棄の途中のウィンドウ、Edit でないウィンドウは偽
    /// - 後: `thread` が作った生きた Edit のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn edit_control(&self, hwnd: Hwnd, thread: kome::ThreadId) -> bool {
        self.windows.get(&hwnd).is_some_and(|window| {
            window.thread == thread && window.life == super::Life::Alive && matches!(window.role, Role::Control(Control { kind: Kind::Edit { .. }, .. }))
        })
    }
}

pub(super) mod combo;
pub(super) mod button;
pub(super) mod hide;
pub(super) mod look;
mod messages;
pub(super) mod repaint;
pub(super) mod order;
pub(super) mod remove;

mod top;
pub(super) use top::create_top_static;

#[cfg(kani)]
mod proofs;
