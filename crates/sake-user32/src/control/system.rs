//! 手続きがホストのシステムのクラスと、クラスの表への登録。

use super::{COMBO_PROC, CONTROL_PROC};
use sake::end::End;
use sake::win::api::Dll;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_user32_core::classes::Usage;
use crate::{Class, Encoding, User};
pub use sake_user32_core::control::SystemClass;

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
/// sakecomctl32 の木の一覧の手続き。
const TREE_PROC: &str = "TreeProc";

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
        SystemClass::Dialog => crate::control::dialog_proc_gate(ctx, Encoding::Ansi)?,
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
        SystemClass::TreeView => crate::needs::api_gate(ctx, Dll::Sakecomctl32, TREE_PROC)?,
        SystemClass::Progress | SystemClass::RichEdit20W | SystemClass::Screen | SystemClass::PopupMenu | SystemClass::ScrollBar | SystemClass::ListBox => crate::needs::api_gate(ctx, Dll::Sakeuser32, CONTROL_PROC)?,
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
        // CS_GLOBALCLASS (guest/comboex.golden の class style と class brush、ブラシは COLOR_WINDOW + 1)。
        SystemClass::ComboBoxEx => (0x4000, 6),
        // CS_GLOBALCLASS (ツールチップは comctl32 のクラスはどのモジュールからも作れる)。
        SystemClass::ToolTip => (0x4000, 0),
        // CS_GLOBALCLASS | CS_DBLCLKS (guest/treeview.golden の class style)。
        SystemClass::TreeView => (0x4008, 0),
        // CS_PARENTDC: これらの子の DC は親のクライアントで切り抜く (Windows 実機 docs/measured/user32.md)。
        SystemClass::Button | SystemClass::Edit | SystemClass::Static | SystemClass::ComboBox | SystemClass::ScrollBar => (sake_user32_core::styles::CS_PARENTDC, 0),
        // CS_PARENTDC | CS_DBLCLKS。
        SystemClass::ListBox => (sake_user32_core::styles::CS_PARENTDC | 0x0008, 0),
        SystemClass::Dialog | SystemClass::Progress | SystemClass::ListView | SystemClass::Header | SystemClass::Screen => (0, 0),
    };
    let entry = Class {
        encoding: if matches!(class, SystemClass::Toolbar | SystemClass::Rebar | SystemClass::StatusBar | SystemClass::ComboBoxEx | SystemClass::ToolTip) { Encoding::Wide } else { Encoding::Ansi }, key: key.into_boxed_slice(), name: class.name().to_vec(), atom, instance: 0, proc_addr,
        style, window_extra: class.window_extra(), icons: sake_user32_core::classes::ClassIcons::NONE, background, cursor: 0, menu_name: None, windows: Usage::default(),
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
        b"SYSTREEVIEW32" => Some(SystemClass::TreeView),
        crate::sysclass::TOOLTIPS_KEY => Some(SystemClass::ToolTip),
        _ => None,
    };
    if let Some(class) = common.filter(|_| crate::needs::comctl32_loaded(ctx)) {
        return ensure_class(ctx, class).map(|(atom, _)| Some(atom));
    }
    crate::api::module_class(ctx, api, key, instance)
}
