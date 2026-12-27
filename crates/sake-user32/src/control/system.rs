//! 手続きがホストのシステムのクラスと、クラスの表への登録。

use super::{COMBO_PROC, CONTROL_PROC};
use sake::end::End;
use sake::win::api::Dll;
use sake::win::ctx::Ctx;
use sake::win::state;
use crate::usage::Usage;
use crate::{Class, Encoding, User};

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
    /// SysTabControl32 (comctl32 5.82。手続きは引き継ぐときと同じ [`crate::inherited::tab`])。
    Tab,
    /// SysListView32 (comctl32 5.82。手続きは [`crate::inherited::listview`])。
    ListView,
    /// SysHeader32 (一覧の見出し。手続きは [`crate::inherited::listview`])。
    Header,
    /// RICHEDIT (riched32 の RichEdit 1.0、[`crate::richedit`])。
    RichEdit,
    /// RichEdit20A (riched32 が一緒に読み込む riched20、[`crate::richedit`])。
    RichEdit20A,
    /// RichEdit20W (riched20 の W 版のクラス)。
    RichEdit20W,
    /// VideoRenderer (動画を映す quartz のウィンドウ、[`crate::screen`])。
    Screen,
    /// #32768 (開いたポップアップメニュー、[`crate::menu::tracking`])。
    PopupMenu,
    /// ToolbarWindow32 (comctl32。手続きは sakecomctl32 の ToolbarProc)。
    Toolbar,
    /// ReBarWindow32 (comctl32。手続きは sakecomctl32 の RebarProc)。
    Rebar,
    /// ScrollBar ([`super::scrollbar`])。
    ScrollBar,
    /// msctls_statusbar32 (comctl32。手続きは sakecomctl32 の StatusProc)。
    StatusBar,
    /// ComboBoxEx32 (comctl32。手続きは sakecomctl32 の ComboExProc)。
    ComboBoxEx,
    /// tooltips_class32 (comctl32。手続きは sakecomctl32 の ToolTipProc)。
    ToolTip,
}

impl SystemClass {
    /// クラスの名前 (Windows の GetClassNameA の綴り)。
    ///
    /// # 契約
    /// - 後: Windows 実機 (guest/dialog.golden の class) の綴り @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Dialog => b"#32770",
            Self::Button => b"Button",
            Self::Edit => b"Edit",
            Self::Static => b"Static",
            Self::ComboBox => b"ComboBox",
            Self::Progress => b"msctls_progress32",
            Self::Tab => b"SysTabControl32",
            Self::ListView => b"SysListView32",
            Self::Header => b"SysHeader32",
            Self::RichEdit => b"RICHEDIT",
            Self::RichEdit20A => b"RichEdit20A",
            Self::RichEdit20W => b"RichEdit20W",
            Self::Screen => b"VideoRenderer",
            Self::PopupMenu => b"#32768",
            Self::Toolbar => b"ToolbarWindow32",
            Self::Rebar => b"ReBarWindow32",
            Self::ScrollBar => b"ScrollBar",
            Self::StatusBar => b"msctls_statusbar32",
            Self::ComboBoxEx => b"ComboBoxEx32",
            Self::ToolTip => b"tooltips_class32",
        }
    }

    /// クラスのアトム (ゲストのクラスの 0xC000 からの番号と重ならない。#32770 は名前の通り 32770)。DLL が登録する大域の
    /// クラス (RICHEDIT・RichEdit20A) はゲストのクラスと同じアトムの表から登録したときに取るので `None`。
    ///
    /// # 契約
    /// - 拒む: DLL のクラスは `None`
    /// - 後: user32 のクラスは 0xC000 より小さい、クラスごとに違う番号 @kani(user_system_class_atoms_differ)
    #[must_use]
    pub const fn atom(self) -> Option<u16> {
        match self {
            Self::Dialog => Some(0x8002),
            Self::Button => Some(0x8080),
            Self::Edit => Some(0x8081),
            Self::Static => Some(0x8082),
            Self::ComboBox => Some(0x8085),
            Self::ScrollBar => Some(0x8084),
            Self::Progress => Some(0x80A0),
            Self::Tab => Some(0x80A1),
            Self::PopupMenu => Some(0x8000),
            Self::Toolbar | Self::Rebar | Self::StatusBar | Self::ComboBoxEx | Self::ListView | Self::Header | Self::RichEdit | Self::RichEdit20A | Self::RichEdit20W | Self::Screen | Self::ToolTip => None,
        }
    }

    /// ウィンドウごとの追加のバイト数 (ダイアログは DLGWINDOWEXTRA。user32 のコントロールは読ませない)。
    ///
    /// # 契約
    /// - 後: ダイアログは 30 (DWLP_MSGRESULT・DWLP_DLGPROC・DWLP_USER の 3 語と Windows の内部の欄)、RICHEDIT・RichEdit20A は 4 (guest/richedit.golden の window_extra)、他は 0 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn window_extra(self) -> u32 {
        match self {
            Self::Dialog => 30,
            Self::Toolbar | Self::Tab | Self::RichEdit | Self::RichEdit20A | Self::RichEdit20W => 4,
            Self::Button | Self::Edit | Self::Static | Self::ComboBox | Self::Progress | Self::ListView | Self::Header | Self::Screen | Self::PopupMenu | Self::Rebar | Self::ScrollBar | Self::StatusBar | Self::ComboBoxEx | Self::ToolTip => 0,
        }
    }
}

/// sakecomctl32 の帯の手続き。
const TOOLBAR_PROC: &str = "ToolbarProc";
/// sakecomctl32 の帯の入れ物の手続き。
const REBAR_PROC: &str = "RebarProc";
/// sakecomctl32 の状態の帯の手続き。
const STATUS_PROC: &str = "StatusProc";

/// sakecomctl32 の項目に画像のあるコンボボックスの手続き。
const COMBO_EX_PROC: &str = "ComboExProc";
/// sakecomctl32 のツールチップの手続き。
const TOOLTIP_PROC: &str = "ToolTipProc";

/// クラス `class` を (無ければ) 登録し、(アトム、手続きの番地) を返す。
///
/// # 契約
/// - 拒む: 境界の入口が尽きれば内部の不変条件の違反
/// - 後: クラスの表にシステムのクラスがあり、そのアトムと手続きの番地 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, SystemClass) -> Result<(u16, u32), End>)]
pub(crate) fn ensure_class(ctx: &mut Ctx<'_, '_, User>, class: SystemClass) -> Result<(u16, u32), End> {
    let key = crate::class_key(class.name().to_vec());
    let found = match class.atom() {
        Some(atom) => ctx.dll().local.classes.contains_key(&atom).then_some(atom),
        None => ctx.dll().find_class(&key, 0),
    };
    if let Some(atom) = found {
        let entry = ctx.dll().local.classes.get(&atom).ok_or(state("システムのクラスが無い"))?;
        return Ok((atom, entry.proc_addr));
    }
    let proc_addr = match class {
        SystemClass::Dialog => crate::needs::api_gate(ctx, Dll::User32, "DefDlgProcA")?,
        SystemClass::ComboBox => crate::needs::api_gate(ctx, Dll::Sakeuser32, COMBO_PROC)?,
        SystemClass::RichEdit => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::derived::RICH_EDIT_PROC)?,
        SystemClass::RichEdit20A => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::derived::RICH_EDIT_20_PROC)?,
        SystemClass::Button => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::derived::BUTTON_PROC)?,
        SystemClass::Static => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::derived::STATIC_PROC)?,
        SystemClass::Edit => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::derived::EDIT_PROC)?,
        SystemClass::Tab => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::sysclass::TAB_PROC)?,
        SystemClass::ListView => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::sysclass::LIST_PROC)?,
        SystemClass::Header => crate::needs::api_gate(ctx, Dll::Sakeuser32, crate::sysclass::HEADER_PROC)?,
        SystemClass::Toolbar => crate::needs::api_gate(ctx, Dll::Sakecomctl32, TOOLBAR_PROC)?,
        SystemClass::Rebar => crate::needs::api_gate(ctx, Dll::Sakecomctl32, REBAR_PROC)?,
        SystemClass::StatusBar => crate::needs::api_gate(ctx, Dll::Sakecomctl32, STATUS_PROC)?,
        SystemClass::ComboBoxEx => crate::needs::api_gate(ctx, Dll::Sakecomctl32, COMBO_EX_PROC)?,
        SystemClass::ToolTip => crate::needs::api_gate(ctx, Dll::Sakecomctl32, TOOLTIP_PROC)?,
        SystemClass::Progress | SystemClass::RichEdit20W | SystemClass::Screen | SystemClass::PopupMenu | SystemClass::ScrollBar => crate::needs::api_gate(ctx, Dll::Sakeuser32, CONTROL_PROC)?,
    };
    let atom = match class.atom() {
        Some(atom) => atom,
        None => ctx.dll_mut().atoms.take().ok_or(End::Limit(kome::Resource::HostMemory))?,
    };
    let (style, background) = match class {
        SystemClass::RichEdit | SystemClass::RichEdit20A | SystemClass::RichEdit20W => (crate::richedit::CLASS_STYLE, crate::richedit::CLASS_BACKGROUND),
        SystemClass::Tab => (crate::sysclass::TAB_STYLE, crate::sysclass::BTNFACE_BACKGROUND),
        // CS_DROPSHADOW | CS_SAVEBITS | CS_DBLCLKS (guest/menudraw.golden)。
        SystemClass::PopupMenu => (0x0002_0808, 0),
        SystemClass::Toolbar | SystemClass::Rebar => (crate::sysclass::TOOLBAR_STYLE, crate::sysclass::TOOLBAR_BACKGROUND),
        // CS_GLOBALCLASS | CS_DBLCLKS | CS_VREDRAW (guest/statusbar.golden)。
        SystemClass::StatusBar => (crate::sysclass::TOOLBAR_STYLE | 1, crate::sysclass::TOOLBAR_BACKGROUND),
        // CS_GLOBALCLASS (guest/comboex.golden の class style。ツールチップは comctl32 のクラスはどのモジュールからも作れる)。
        SystemClass::ComboBoxEx | SystemClass::ToolTip => (0x4000, 0),
        // CS_PARENTDC: これらの子の DC は親のクライアントで切り抜く (Windows 実機 docs/measured/user32.md)。
        SystemClass::Button | SystemClass::Edit | SystemClass::Static | SystemClass::ComboBox | SystemClass::ScrollBar => (sake_user32_core::styles::CS_PARENTDC, 0),
        SystemClass::Dialog | SystemClass::Progress | SystemClass::ListView | SystemClass::Header | SystemClass::Screen => (0, 0),
    };
    let entry = Class {
        encoding: if matches!(class, SystemClass::Toolbar | SystemClass::Rebar | SystemClass::StatusBar | SystemClass::ComboBoxEx | SystemClass::ToolTip) { Encoding::Wide } else { Encoding::Ansi }, key: key.into_boxed_slice(), name: class.name().to_vec(), atom, instance: 0, proc_addr,
        style, window_extra: class.window_extra(), icons: crate::class::icon::ClassIcons::NONE, background, cursor: 0, menu_name: None, windows: Usage::default(),
    };
    ctx.dll_mut().local.classes.insert(atom, entry);
    Ok((atom, proc_addr))
}

/// CreateWindowEx が名前 `key` (大文字にした名前) で引く、ゲストかモジュールのクラスのアトム。comctl32 の帯のクラスは
/// 無ければここで登録する。
///
/// # 契約
/// - 拒む: [`crate::api::module_class`] と [`ensure_class`] の拒むもの
/// - 後: クラスがあればそのアトム @test(sake::guests toolbar::the_default_host_matches_windows) @test(sake::guests childwin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`ensure_class`] の失敗
pub(crate) fn system_class(ctx: &mut Ctx<'_, '_, User>, api: &'static str, key: &[u8], instance: u32) -> Result<Option<u16>, End> {
    let common = match key {
        b"TOOLBARWINDOW32" => Some(SystemClass::Toolbar),
        b"REBARWINDOW32" => Some(SystemClass::Rebar),
        b"MSCTLS_STATUSBAR32" => Some(SystemClass::StatusBar),
        b"COMBOBOXEX32" => Some(SystemClass::ComboBoxEx),
        crate::sysclass::TOOLTIPS_KEY => Some(SystemClass::ToolTip),
        _ => None,
    };
    if let Some(class) = common.filter(|_| crate::needs::comctl32_loaded(ctx)) {
        return ensure_class(ctx, class).map(|(atom, _)| Some(atom));
    }
    crate::api::module_class(ctx, api, key, instance)
}
