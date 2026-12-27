//! コントロールの種類と、種類だけで決まる振る舞い。

use sake_geom::Size;
use sake_save::Save;
use sake_winapi::args::MessageNumber;
use sake_winapi::error::WinError;

use super::list::List;
use super::style::{CBS_AUTOHSCROLL, COMBO_EDIT_STYLE, ES_AUTOHSCROLL, ETCHED_THICKNESS, SS_NOTIFY, WS_EX_CLIENTEDGE, WS_EX_STATICEDGE, WS_VSCROLL};
use super::{Mouse, Prepares};
use crate::edit_frame::Frame;
use crate::look::Mark;
use crate::selection::Selection;
use crate::template::{ItemClass, Styles};

/// 拡張の様式 `ex_style` の一行の入力欄の枠。
#[must_use]
pub const fn frame(ex_style: u32) -> Frame {
    Frame { edged: ex_style & WS_EX_CLIENTEDGE != 0 }
}

/// コントロールの種類ごとの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 文字の Static (SS_LEFT・SS_CENTER・SS_RIGHT・SS_LEFTNOWORDWRAP)。
    TextStatic,
    /// 像の Static (作るときは SS_BITMAP の像の無いもの)。
    ImageStatic {
        /// STM_SETIMAGE で替えたビットマップ (0 は無い)。
        image: u32,
    },
    /// アイコンの Static (SS_ICON)。
    IconStatic {
        /// 表示するアイコンのハンドル (0 は無い)。
        icon: u32,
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
    },
    /// チェックボックス (BS_CHECKBOX・BS_AUTOCHECKBOX)。
    CheckBox {
        /// 押すと印を自分で替える (BS_AUTOCHECKBOX) か。
        automatic: bool,
        /// 印があるか。
        checked: bool,
        /// 印の形 (四角のチェックか、丸のラジオボタン)。
        mark: Mark,
    },
    /// 組の枠 (BS_GROUPBOX)。
    GroupBox,
    /// Edit。
    Edit {
        /// 複数行 (ES_MULTILINE) か。
        multiline: bool,
        /// コンボボックスの中の Edit か。
        in_combo: bool,
        /// 選んだ文字の範囲。
        selection: Selection,
    },
    /// CBS_DROPDOWN の ComboBox。
    ComboBox {
        /// 一覧。
        list: Box<List>,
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
    /// RICHEDIT (sake-user32 の control::richedit)。
    RichEdit {
        /// 文字の数の上限 (EM_GETLIMITTEXT の答え)。
        limit: u32,
        /// 空の文字の全体を選んでいるか (他の選択は、いつも文字の終わりの空の選択)。
        whole: bool,
    },
    /// MessageBoxA の本文 (複数行の Static)。
    MessageText,
    /// Common-Controls 6 の manifest のプロセスの msctls_progress32 (視覚スタイルの棒。sake-user32 の derived::progress)。
    ThemedProgress {
        /// 棒の状態。
        bar: Box<crate::progress::Bar>,
    },
    /// 親が WM_DRAWITEM で描く押しボタン (BS_OWNERDRAW)。
    OwnerButton,
    /// システムの ScrollBar (sake-user32 の control::scrollbar)。
    ScrollBar {
        /// 縦の棒 (SBS_VERT) か。
        vertical: bool,
        /// 範囲と押しの覚え。
        held: Box<crate::scrollctl::press::Held>,
    },
}

impl Kind {
    /// この種類のコントロールの手続きが受ける番号 `message`。`sixteen` は 16 ビットのプログラムで、ボタンの番号とアイコンの Static の番号は `WM_USER` から。
    ///
    /// # 契約
    /// - 後: 16 ビットのプログラムの押せるコントロールとアイコンの Static は 32 ビットの番号、他はそのまま @test(buttons)
    #[must_use]
    #[flux_rs::spec(fn(&Self, bool, MessageNumber) -> MessageNumber)]
    pub const fn numbered(&self, sixteen: bool, message: MessageNumber) -> MessageNumber {
        if !sixteen {
            message
        } else if matches!(self, Self::IconStatic { .. }) {
            MessageNumber(crate::wow::icon_number(message.0))
        } else if self.presses() {
            MessageNumber(crate::wow::button_number(message.0))
        } else {
            message
        }
    }

    /// 様式 `style` の、見えるコントロールのマウスのメッセージの受け方 (Windows 実機 guest/ctlinput.golden の over.text・over.check、
    /// 止めたものは stopping.up・over.stopped)。
    ///
    /// # 契約
    /// - 後: 止めたものは飛ばされ、使えるボタンと縁の無い一行の Edit は受け、SS_NOTIFY の無い使える文字の Static と組の枠は通し、他は測っていない @kani(user_control_mouse) @test(sake::guests ctlinput::the_default_host_matches_windows)
    #[must_use]
    pub const fn mouse(&self, style: u32) -> Mouse {
        if style & crate::styles::WS_DISABLED != 0 {
            return Mouse::Stopped;
        }
        // 欄を分ける腕と条件を match に並べると、篩型の検査器が落ちる (docs/flux.md)。
        if let Self::Edit { multiline: false, in_combo: false, .. } = self
            && style & 0xFFFF & !ES_AUTOHSCROLL == 0
        {
            return Mouse::Takes;
        }
        match self {
            Self::PushButton { .. } | Self::CheckBox { .. } | Self::OwnerButton | Self::ScrollBar { .. } => Mouse::Takes,
            Self::TextStatic if style & SS_NOTIFY == 0 => Mouse::Through,
            Self::GroupBox | Self::MessageText => Mouse::Through,
            Self::TextStatic | Self::ImageStatic { .. } | Self::IconStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::Edit { .. } | Self::ComboBox { .. } | Self::Progress { .. } | Self::ThemedProgress { .. } | Self::RichEdit { .. } => Mouse::Unmeasured,
        }
    }

    /// WM_SETFONT を覚えるか (像と刻んだ線と枠の Static は覚えない。Windows 実機 guest/dialog.golden の font。RICHEDIT の
    /// WM_GETFONT は WM_SETFONT の後も 0、guest/richedit.golden の rich.font_is_dialog)。
    ///
    /// # 契約
    /// - 後: 像・刻んだ線・枠の Static と RICHEDIT は偽、他は真 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn takes_font(&self) -> bool {
        !matches!(self, Self::ImageStatic { .. } | Self::IconStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::RichEdit { .. })
    }

    /// 押せるボタン (押しボタン・チェックボックス・親の描くボタン) か。
    ///
    /// # 契約
    /// - 後: 押しボタン・チェックボックス・親の描くボタンは真、他は偽 @test(sake::guests dxclick::the_default_host_matches_windows)
    #[must_use]
    pub const fn presses(&self) -> bool {
        matches!(self, Self::PushButton { .. } | Self::CheckBox { .. } | Self::OwnerButton)
    }

    /// ダイアログの子として作ったときに残る最後のエラー (Windows 実機 guest/oncedialog.golden の子の種類ごとのダイアログ:
    /// 進み具合の棒 (comctl32) だけが ERROR_INVALID_HANDLE を残し、他は変えない。guest/richedit.golden の create: RICHEDIT は
    /// ERROR_ACCESS_DENIED を残す)。
    ///
    /// # 契約
    /// - 拒む: 進み具合の棒と RICHEDIT の他は `None` (最後のエラーを変えない) @test(sake::guests oncedialog::the_default_host_matches_windows)
    /// - 後: 進み具合の棒は ERROR_INVALID_HANDLE、RICHEDIT は ERROR_ACCESS_DENIED @test(sake::guests oncedialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn created_error(&self) -> Option<WinError> {
        match self {
            Self::Progress { .. } | Self::ThemedProgress { .. } => Some(WinError::INVALID_HANDLE),
            Self::RichEdit { .. } => Some(WinError::ACCESS_DENIED),
            Self::TextStatic | Self::ImageStatic { .. } | Self::IconStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::PushButton { .. } | Self::OwnerButton | Self::CheckBox { .. } | Self::GroupBox | Self::Edit { .. } | Self::ComboBox { .. } | Self::MessageText | Self::ScrollBar { .. } => None,
        }
    }

    /// 様式 `style` のダイアログの子として作ると済む、プロセスで一度だけの準備 (Windows 実機 guest/dlgfirst.golden・dlgcombo.golden・
    /// dlgrich.golden・oncedialog.golden・childdlgerr.golden)。最初の SM_CXSIZE の準備は、縦のスクロールバーを作る子が済ませる。
    ///
    /// # 契約
    /// - 後: 進み具合の棒は最初の SM_CXSIZE と最初のダイアログの準備、WS_VSCROLL のある Edit・コンボボックス・RICHEDIT は最初の SM_CXSIZE の準備、他は無し @test(sake::guests dlgrich::the_default_host_matches_windows) @test(sake::guests dlgfirst::the_default_host_matches_windows) @test(sake::guests dlgcombo::the_default_host_matches_windows) @test(sake::guests oncedialog::the_default_host_matches_windows) @test(sake::guests childdlgerr::the_default_host_matches_windows) @kani(user_control_prepares)
    #[must_use]
    pub const fn prepares(&self, style: u32) -> Prepares {
        match self {
            Self::Progress { .. } | Self::ThemedProgress { .. } => Prepares::SizeAndDialog,
            Self::Edit { .. } | Self::ComboBox { .. } | Self::RichEdit { .. } => if style & WS_VSCROLL != 0 { Prepares::Size } else { Prepares::Nothing },
            Self::TextStatic | Self::ImageStatic { .. } | Self::IconStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::PushButton { .. } | Self::OwnerButton | Self::CheckBox { .. } | Self::GroupBox | Self::MessageText | Self::ScrollBar { .. } => Prepares::Nothing,
        }
    }

    /// ラジオボタンか。
    ///
    /// # 契約
    /// - 後: 丸の印のチェックのボタンは真、他は偽 @test(sake::guests radio::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_radio(&self) -> bool {
        matches!(self, Self::CheckBox { mark: Mark::Dot, .. })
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
        const DLGC_RADIOBUTTON: u32 = 0x0040;
        const DLGC_DEFPUSHBUTTON: u32 = 0x0010;
        const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
        const DLGC_WANTCHARS: u32 = 0x0080;
        const DLGC_STATIC: u32 = 0x0100;
        const DLGC_BUTTON: u32 = 0x2000;
        Some(match self {
            Self::TextStatic | Self::ImageStatic { .. } | Self::IconStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::GroupBox | Self::MessageText => DLGC_STATIC,
            Self::PushButton { default: true } => DLGC_BUTTON | DLGC_DEFPUSHBUTTON,
            Self::PushButton { default: false } => DLGC_BUTTON | DLGC_UNDEFPUSHBUTTON,
            Self::CheckBox { mark: Mark::Dot, .. } => DLGC_BUTTON | DLGC_RADIOBUTTON,
            Self::CheckBox { mark: Mark::Tick, .. } | Self::OwnerButton => DLGC_BUTTON,
            Self::Edit { multiline: true, .. } => DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS | DLGC_WANTALLKEYS,
            Self::Edit { multiline: false, .. } => DLGC_WANTCHARS | DLGC_HASSETSEL | DLGC_WANTARROWS,
            Self::ComboBox { .. } => DLGC_WANTCHARS | DLGC_WANTARROWS,
            Self::ScrollBar { .. } => 1,
            Self::Progress { .. } | Self::ThemedProgress { .. } => 0,
            Self::RichEdit { .. } => return None,
        })
    }
}

/// 種類 `kind`・様式 `style`・拡張の様式 `ex_style` のコントロールは、コンボボックスの外の、絵と入力を測った一行の Edit か
/// (WS_EX_STATICEDGE が無く、ES_AUTOHSCROLL の他の ES_* が無い。Windows 実機 guest/editline.golden)。
///
/// # 契約
/// - 後: 上の Edit なら真 @test(sake::guests editline::the_default_host_matches_windows)
#[must_use]
pub const fn plain_edit(kind: &Kind, Styles { style, ex_style }: Styles) -> bool {
    matches!(kind, Kind::Edit { multiline: false, in_combo: false, .. }) && style & 0xFFFF & !ES_AUTOHSCROLL == 0 && ex_style & WS_EX_STATICEDGE == 0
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
        Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } | Kind::ScrollBar { .. } => size,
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

/// 名前で書いた項目のクラスを、システムのクラスの名前 (大文字と小文字を区別しない) なら番号のクラスにする。
///
/// # 契約
/// - 後: Button・Edit・Static・ListBox・ScrollBar・ComboBox の名前は番号のクラス、他は ASCII を小文字にした名前 @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn named(name: &[u16]) -> ItemClass {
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

/// ボタンの様式の下位 16 ビット `body` のチェックボックスかラジオボタン。
///
/// # 契約
/// - 拒む: その他のボタンなら `None` @test(sake::guests radio::the_default_host_matches_windows)
/// - 後: BS_CHECKBOX (2)・BS_AUTOCHECKBOX (3) は四角、BS_RADIOBUTTON (4)・BS_AUTORADIOBUTTON (9) は丸の印で、3 と 9 は自分で印を替える @test(sake::guests radio::the_default_host_matches_windows)
pub(crate) const fn check_button(body: u32) -> Option<Kind> {
    let (automatic, mark) = match body {
        2 => (false, Mark::Tick),
        3 => (true, Mark::Tick),
        4 => (false, Mark::Dot),
        9 => (true, Mark::Dot),
        _ => return None,
    };
    Some(Kind::CheckBox { automatic, checked: false, mark })
}
