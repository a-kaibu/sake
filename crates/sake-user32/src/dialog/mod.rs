//! ダイアログ (user32 の DialogBoxParamA・DialogBoxIndirectParamA・CreateDialogParamA・CreateDialogIndirectParamA・EndDialog・DefDlgProcA・ダイアログの項目の関数) と、そのテンプレートの解釈 ([`template`])。
//!
//! Windows 実機 (guest/dialog.golden) で測った DialogBoxParamA の順 (DialogBoxIndirectParamA は資源を引かずにメモリのテンプレートを読む
//! ほかは同じ。guest/dlgindirect.golden):
//! 1. 資源の RT_DIALOG を引く (無い名前は ERROR_RESOURCE_NAME_NOT_FOUND で -1)。
//! 2. ダイアログ (クラス #32770、手続き DefDlgProcA) を隠したまま作る。様式は WS_VISIBLE を外して WS_CLIPSIBLINGS と DS_3DLOOK を
//!    足し、拡張の様式は WS_EX_DLGMODALFRAME (DS_MODALFRAME)・WS_EX_WINDOWEDGE・WS_EX_CONTROLPARENT。クライアントの大きさは
//!    ダイアログの単位を基準の単位で MulDiv した値で、DS_CENTER は作業の領域の真ん中 (割り算は切り捨て) に置く。作成の
//!    メッセージはダイアログの手続きへ届かない (DWLP_DLGPROC は作った後で置く)。
//! 3. WM_SETFONT (テンプレートの書体のフォント、0) を送り、子をテンプレートの順に作る (子は WS_EX_NOPARENTNOTIFY を足す)。
//! 4. WM_INITDIALOG (最初の WS_TABSTOP の子、引数) を送る。0 でない答えはその子をフォーカスの行き先として覚える (隠れている
//!    間は移さない)。
//! 5. WM_INITDIALOG の中で EndDialog が呼ばれていれば、WM_CHANGEUISTATE (UIS_INITIALIZE、0) を送ってから壊し
//!    (0x0090・WM_DESTROY・子・WM_NCDESTROY)、最後の EndDialog の値を返す (最後のエラーは 0)。
//!
//! EndDialog は値を覚え、SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING を送って TRUE を返す (最後のエラーは変えない。隠れた
//! ダイアログには WM_WINDOWPOSCHANGED を送らない)。DefDlgProcA は DWLP_MSGRESULT を 0 にしてダイアログの手続きを呼び、0 なら
//! 既定の処理 (WM_GETFONT はダイアログのフォント、DM_GETDEFID は既定の押しボタンの番号と DC_HASDEFID)、0 でなければ
//! WM_INITDIALOG・WM_CTLCOLOR* などは手続きの答えを、他は DWLP_MSGRESULT を返す。

pub(crate) mod checks;
mod defdlg;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{Hinstance, Param};
use self::defdlg::{def_dlg_proc_a, def_dlg_proc_w};
pub(crate) use self::defdlg::def_dlg_returned;
pub(super) mod items;
pub(crate) mod modal;
mod end;
pub(crate) mod show;
pub(crate) use self::show::painted;
mod units;
pub use self::units::{centered, to_pixels};
use sake::win::kernel32::codepage::ansi;
use self::units::font_height;
pub(super) mod message;
pub(super) mod navigate;
pub(super) mod own_class;
pub(super) mod owner;
#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::pe::Key;
use sake::run::CodePage;
use sake::text::Wide;
use sake::win::api::{Api, Dll, unsupported};
use crate::then::UserThen;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use kome::ThreadId;
use super::control::{self, Control, Kind, SystemClass};
use super::Encoding;
use super::derived::{UIS_INITIALIZE, WM_CHANGEUISTATE};
use self::end::end_dialog;
use self::owner::Opening;
mod child;
use super::{Family, Hwnd, Life, Rect, Role, Window};
use sake_user32_core::placing::Placing;
use sake_user32_core::template::{self, Name, Template};
use sake_geom::{Point, Size};
use sake_gdi32::text::font::BaseUnitsError;

/// ダイアログの関数。
pub static APIS: [Api; 9] = [
    row!(User32, "DialogBoxParamA", dialog_box_param_a, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "DialogBoxParamW", dialog_box_param_w, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "CreateDialogParamW", create_dialog_param_w, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "DialogBoxIndirectParamA", dialog_box_indirect_param_a, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "CreateDialogParamA", create_dialog_param_a, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "CreateDialogIndirectParamA", create_dialog_indirect_param_a, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "EndDialog", end_dialog, crate::frame::FirstUse::BOTH),
    row!(User32, "DefDlgProcA", def_dlg_proc_a, crate::frame::FirstUse::BOTH),
    row!(User32, "DefDlgProcW", def_dlg_proc_w, crate::frame::FirstUse::BOTH),
];

/// RT_DIALOG。
const RT_DIALOG: u16 = 5;
/// DS_3DLOOK。
const DS_3DLOOK: u32 = 0x0004;
/// DS_FIXEDSYS (DS_SETFONT と一緒に DS_SHELLFONT。[`shell_face`])。
const DS_FIXEDSYS: u32 = 0x0008;
/// DS_MODALFRAME。
const DS_MODALFRAME: u32 = 0x0080;
/// DS_CONTEXTHELP (DS_MODALFRAME と一緒のものを測った。WS_EX_CONTEXTHELP を足す)。
const DS_CONTEXTHELP: u32 = 0x2000;
/// WS_EX_CONTEXTHELP。
const WS_EX_CONTEXTHELP: u32 = 0x0400;
/// DS_CENTER。
const DS_CENTER: u32 = 0x0800;
/// DS_ABSALIGN: 位置を画面の左上から測る。
const DS_ABSALIGN: u32 = 0x0001;
/// 測ったダイアログの様式 (DS_3DLOOK・DS_FIXEDSYS・DS_SETFONT・DS_MODALFRAME・DS_CENTER・DS_CONTEXTHELP)。
const DS_MEASURED: u32 = DS_3DLOOK | DS_FIXEDSYS | template::DS_SETFONT | DS_MODALFRAME | DS_CENTER | DS_CONTEXTHELP | DS_ABSALIGN;
/// 題名の欄とシステムメニューのあるポップアップの様式 (WS_POPUP・WS_CAPTION・WS_SYSMENU。Windows 実機 guest/dxmenu.golden の style・ex: 拡張の
/// 様式に WS_EX_WINDOWEDGE が付く)。
const MENU_POPUP: u32 = 0x80C8_0000;
/// 題名の欄の無い、ダイアログの枠だけのポップアップの様式 (WS_POPUP・WS_DLGFRAME。Windows 実機 guest/dlgnofont.golden の thin: 拡張の
/// 様式に WS_EX_WINDOWEDGE が付く)。
const THIN_POPUP: u32 = 0x8040_0000;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_TABSTOP。
const WS_TABSTOP: u32 = 0x0001_0000;
/// WS_EX_DLGMODALFRAME。
pub(super) const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
/// WS_EX_NOPARENTNOTIFY。
const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;
/// WS_EX_CONTROLPARENT。
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
/// DWLP_MSGRESULT。
const DWLP_MSGRESULT: usize = 0;
/// DWLP_DLGPROC。
const DWLP_DLGPROC: usize = 4;
/// WM_INITDIALOG。
const WM_INITDIALOG: u32 = 0x0110;
/// DM_GETDEFID。
const DM_GETDEFID: u32 = 0x0400;
/// GetDialogBaseUnits (系の書体の 8 × 16。Windows 実機 guest/dialog.golden の base.units)。
const SYSTEM_BASE_UNITS: u32 = 0x0010_0008;
/// [`SYSTEM_BASE_UNITS`] の横と縦。
const SYSTEM_UNITS: (i32, i32) = (8, 16);

/// ダイアログの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Modal {
    /// テンプレートの書体のフォント (DS_SETFONT)。
    #[save(1)]
    pub font: u32,
    /// 基準の単位 (横、縦)。
    #[save(2)]
    pub units: (i32, i32),
    /// 既定の押しボタンの番号 (無ければ 0)。
    #[save(3)]
    pub def_id: u32,
    /// 見せたときにフォーカスを移す子。
    #[save(4)]
    pub focus: Option<Hwnd>,
    /// EndDialog の値 (まだなら `None`)。
    #[save(5)]
    pub ended: Option<u32>,
    /// WM_INITDIALOG の引数。
    #[save(6)]
    pub param: u32,
    /// 開くときに止めた持ち主 (EndDialog が動かす)。
    #[save(7)]
    pub owner: Option<Hwnd>,
    /// 開き方。
    #[save(8, absent = Mode::Modal)]
    pub mode: Mode,
    /// DialogBoxParamW・CreateDialogParamW で作った (ダイアログとテンプレートの子が Unicode の窓)。
    #[save(9, absent = false)]
    pub wide: bool,
    /// 輪がメッセージを取り出してから、持ち主へ WM_ENTERIDLE を送った。
    #[save(10, absent = false)]
    pub idle_told: bool,
}

/// ダイアログの開き方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Mode {
    /// DialogBoxParamA・DialogBoxIndirectParamA: EndDialog まで戻らない。
    #[default]
    #[save(1)]
    Modal,
    /// CreateDialogParamA: WM_INITDIALOG の後でウィンドウを返す。
    #[save(2)]
    Modeless,
}

impl Modal {
    /// EndDialog の値 `value` を覚えた状態 (最後の値が DialogBoxParamA の答え)。
    ///
    /// # 契約
    /// - 後: `ended` が `Some(value)` で、他の欄は同じ (Windows 実機 guest/dialog.golden の end.again と init.result: 二度目の値が答え) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_dialog_end_value)
    ///
    /// 篩型で絞らない: 値はどの値でも (覚えるだけ)
    #[must_use]
    pub const fn ended_with(self, value: u32) -> Self {
        Modal { ended: Some(value), ..self }
    }
}

/// DialogBoxParamA の続きの段 (戻ってきたメッセージ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum DialogStep {
    /// ダイアログへの WM_SETFONT。
    #[save(1)]
    Font,
    /// WM_INITDIALOG。
    #[save(2)]
    Init,
    /// WM_CHANGEUISTATE。
    #[save(3)]
    UiState,
    /// メッセージの輪が渡したメッセージ。
    #[save(4)]
    Dispatched,
    /// 子のダイアログの親への WM_PARENTNOTIFY。
    #[save(5)]
    Notified,
}

/// 追加のバイトの `offset` に語 `value` を書く (外なら何もしない)。
#[flux_rs::spec(fn(&mut [u8], usize, u32))]
fn put_word(extra: &mut [u8], offset: usize, value: u32) {
    if let Some(slot) = extra.get_mut(offset..offset.saturating_add(4)) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

/// ダイアログ `hwnd` の状態。
fn modal(user: &User, hwnd: Hwnd) -> Option<&Modal> {
    match user.windows.get(&hwnd).map(|window| &window.role) {
        Some(Role::Dialog(modal)) => Some(modal),
        Some(Role::Guest | Role::Derived(_) | Role::Control(_) | Role::Screen) | None => None,
    }
}

/// ダイアログ `hwnd` の変えられる状態。
pub(crate) fn modal_mut(user: &mut User, hwnd: Hwnd) -> Result<&mut Modal, End> {
    match user.windows.get_mut(hwnd).map(|window| &mut window.role) {
        Some(Role::Dialog(modal)) => Ok(modal),
        Some(Role::Guest | Role::Derived(_) | Role::Control(_) | Role::Screen) | None => Err(state("ダイアログが無い")),
    }
}

/// 親 `parent` の、番号 `id` の (直の) 子。
///
/// # 契約
/// - 拒む: 親が無いか、番号が `id` の子が無ければ `None`
/// - 後: 子の並びの順で最初の、番号が `id` の子 @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn child_by_id(user: &User, parent: Hwnd, id: u32) -> Option<Hwnd> {
    let window = user.windows.get(&parent)?;
    let children: Vec<(Hwnd, Family)> = window.children.iter().filter_map(|child| user.windows.get(child).map(|entry| (*child, entry.family))).collect();
    first_item(&children, parent, id)
}

/// 子の並び `children` (番号と家族の位置) のうち、親 `parent` の番号 `id` の最初の子。
///
/// # 契約
/// - 拒む: 当てはまる子が無ければ `None`
/// - 後: 並びの順で最初の、家族の位置が (`parent` の子、番号 `id`) の子 (Windows 実機 guest/dialog.golden の item.ok・item.missing) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_dialog_item_lookup)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
pub fn first_item(children: &[(Hwnd, Family)], parent: Hwnd, id: u32) -> Option<Hwnd> {
    children.iter().find(|(_, family)| *family == Family::Child { parent, id }).map(|(child, _)| *child)
}

/// ダイアログの最初の WS_TABSTOP の子 (WS_VISIBLE があり WS_DISABLED が無いもの)。
///
/// # 契約
/// - 拒む: 当てはまる子が無ければ `None`
/// - 後: 子の並びの順で最初の、WS_TABSTOP と WS_VISIBLE があり WS_DISABLED が無い子 (Windows 実機 guest/dialog.golden の init.wparam) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn first_tab_stop(user: &User, hwnd: Hwnd) -> Option<Hwnd> {
    let window = user.windows.get(&hwnd)?;
    window.children.iter().copied().find(|child| {
        user.windows.get(child).is_some_and(|entry| entry.style & (WS_TABSTOP | WS_VISIBLE | super::family::WS_DISABLED) == WS_TABSTOP | WS_VISIBLE)
    })
}

/// ホストが作るウィンドウの形。
pub(crate) struct Shape {
    /// クラス。
    pub(crate) class: SystemClass,
    /// 様式。
    pub(crate) style: u32,
    /// 拡張の様式。
    pub(crate) ex_style: u32,
    /// ウィンドウの長方形 (画面の座標)。
    pub(crate) window: Rect,
    /// クライアントの長方形 (画面の座標)。
    pub(crate) client: Rect,
    /// 題名。
    pub(crate) text: Wide,
    /// 家族の中の位置。
    pub(crate) family: Family,
    /// 手続きの持ち主。
    pub(crate) role: Role,
}

/// ホストの手続きのウィンドウを作って登録する (作成のメッセージは送らない)。子なら親の子の並びの終わりに足す。
///
/// # 契約
/// - 拒む: ウィンドウの番号が尽きれば `Limit`、境界の入口が尽きれば内部の不変条件の違反
/// - 後: 生きた (作り終えた) 新しいウィンドウを登録し、クラスのウィンドウの数を足してハンドルを返す @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスを登録した後で番号が尽きる
///
/// 篩型で絞らない: インスタンスはどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, Shape) -> Result<Hwnd, End>)]
pub(crate) fn insert(ctx: &mut Ctx<'_, '_, User>, instance: u32, shape: Shape) -> Result<Hwnd, End> {
    let (atom, proc_addr) = control::ensure_class(ctx, shape.class)?;
    let thread = ctx.at().thread;
    let hwnd = ctx.dll_mut().take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    if let Some(class) = ctx.dll_mut().local.classes.get_mut(&atom) {
        class.windows = class.windows.created();
    }
    let window = Window {
        atom,
        thread,
        proc_addr,
        style: shape.style,
        ex_style: shape.ex_style,
        instance,
        window: shape.window,
        seat: super::seat::Seat::new(shape.client, shape.style & WS_VISIBLE != 0 && !super::family::listed(shape.family)),
        text: shape.text,
        user_data: 0,
        extra: vec![0; sake::guest::host_len(shape.class.window_extra())].into(),
        life: Life::Alive,
        update: crate::update::Update::default(),
        erase: false,
        unerased: false,
        size_pending: false,
        border: super::Border::Raw,
        icons: super::caption::Icons::default(),
        ime_status_open: false,
        deactivations: 0,
        left: crate::Moves::default(),
        shutdown_reason: false,
        cues_hidden: false,
        props: Vec::new(),
        menu: None,
        system_menu: None,
        scroll: None,
        family: shape.family,
        children: Vec::new(),
        role: shape.role,
    };
    super::stacking::enter(ctx, hwnd, window);
    if let Family::Child { parent, .. } = shape.family {
        ctx.dll_mut().windows.get_mut(parent).ok_or(state("子の親が無い"))?.children.push(hwnd);
    }
    Ok(hwnd)
}

/// 子の長方形 `rect` の枠の幅 (WS_BORDER は 1、WS_EX_STATICEDGE は 1、WS_EX_CLIENTEDGE は 2 を足す)。
///
/// # 契約
/// - 後: 枠の幅の和 @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを見るだけ)
#[must_use]
pub(super) const fn child_edge(style: u32, ex_style: u32) -> i32 {
    let border: i32 = if style & control::WS_BORDER != 0 { 1 } else { 0 };
    let static_edge = if ex_style & control::WS_EX_STATICEDGE != 0 { 1 } else { 0 };
    let client_edge = if ex_style & control::WS_EX_CLIENTEDGE != 0 { 2 } else { 0 };
    border.saturating_add(static_edge).saturating_add(client_edge)
}

/// 長方形 `rect` を各辺から `edge` だけ縮めたもの (潰れれば幅か高さが 0)。
#[must_use]
pub(super) fn inset(rect: Rect, edge: i32) -> Rect {
    let left = rect.left.saturating_add(edge);
    let top = rect.top.saturating_add(edge);
    Rect { left, top, right: rect.right.saturating_sub(edge).max(left), bottom: rect.bottom.saturating_sub(edge).max(top) }
}

/// # 契約
/// - 拒む: 測っていない持ち主 ([`owner::owner_of`])、ダイアログの資源の無いモジュール、壊れたテンプレート、測っていない様式・拡張の様式・メニュー・クラス・書体の無いテンプレート、
///   メモリのフォントでない書体、作業の領域より大きいダイアログなら `End`
/// - 後: NULL のモジュールは実行ファイルの資源を引く (@test(sake::guests dlgnull::the_default_host_matches_windows))。無い名前は ERROR_RESOURCE_NAME_NOT_FOUND で -1。他は持ち主があれば止めて (WM_CANCELMODE → WS_DISABLED → WM_ENABLE)、ダイアログを隠したまま作り、WM_SETFONT を送る (続きは [`step`]) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか、フォントを作った後で止まる
/// - 順序: 資源を引く → 持ち主を止める → フォント → ダイアログを作る → WM_SETFONT
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
fn dialog_box_param_a(ctx: &mut Ctx<'_, '_, User>, (instance, name, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    let bytes = match template_resource(ctx, API, Encoding::Ansi, instance, name, u32::MAX)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    open(ctx, API, (Mode::Modal, Encoding::Ansi), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: [`dialog_box_param_a`] の拒むもの
/// - 後: 名前を UTF-16 で読み、ダイアログとテンプレートの子を Unicode の窓にする他は [`dialog_box_param_a`] と同じ (Windows 実機 guest/dlgwide.golden) @test(sake::guests dlgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか、フォントを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
fn dialog_box_param_w(ctx: &mut Ctx<'_, '_, User>, (instance, name, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamW";
    let bytes = match template_resource(ctx, API, Encoding::Wide, instance, name, u32::MAX)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    open(ctx, API, (Mode::Modal, Encoding::Wide), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: [`create_dialog_param_a`] の拒むもの
/// - 後: 名前を UTF-16 で読み、ダイアログとテンプレートの子を Unicode の窓にする他は [`create_dialog_param_a`] と同じ (Windows 実機 guest/dlgwide.golden) @test(sake::guests dlgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか、フォントを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
fn create_dialog_param_w(ctx: &mut Ctx<'_, '_, User>, (instance, name, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    const API: &str = "CreateDialogParamW";
    let bytes = match template_resource(ctx, API, Encoding::Wide, instance, name, 0)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    open(ctx, API, (Mode::Modeless, Encoding::Wide), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: ダイアログの資源の無いモジュール、壊れたテンプレート、[`dialog_box_param_a`] のテンプレートと持ち主の拒むもの
/// - 後: 無い名前は ERROR_RESOURCE_NAME_NOT_FOUND で NULL。他は [`dialog_box_param_a`] と同じにダイアログを作り、WM_INITDIALOG の後でウィンドウを返す (持ち主は止めない。[`step`]) @test(sake::guests dlgmodeless::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか、フォントを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
fn create_dialog_param_a(ctx: &mut Ctx<'_, '_, User>, (instance, name, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    const API: &str = "CreateDialogParamA";
    let bytes = match template_resource(ctx, API, Encoding::Ansi, instance, name, 0)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    open(ctx, API, (Mode::Modeless, Encoding::Ansi), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: 壊れたか読めないテンプレート、[`dialog_box_param_a`] のテンプレートの拒むもの
/// - 後: ゲストのメモリのテンプレートを読める所まで読み、[`dialog_box_param_a`] の資源のテンプレートと同じに開く。モジュールは引かない (NULL のままの GWL_HINSTANCE になる) @test(sake::guests dlgindirect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — テンプレートを読むか、フォントを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
fn dialog_box_indirect_param_a(ctx: &mut Ctx<'_, '_, User>, (instance, template, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    let bytes = super::menu::resource::readable(ctx, template.get())?;
    open(ctx, "DialogBoxIndirectParamA", (Mode::Modal, Encoding::Ansi), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: 壊れたか読めないテンプレート、[`create_dialog_param_a`] のテンプレートと持ち主の拒むもの
/// - 後: ゲストのメモリのテンプレートを読める所まで読み、[`create_dialog_param_a`] の資源のテンプレートと同じに作る @test(sake::guests dlgcreateindirect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — テンプレートを読むか、フォントを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
fn create_dialog_indirect_param_a(ctx: &mut Ctx<'_, '_, User>, (instance, template, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    let bytes = super::menu::resource::readable(ctx, template.get())?;
    open(ctx, "CreateDialogIndirectParamA", (Mode::Modeless, Encoding::Ansi), &bytes, (instance, owner, dlgproc, param))
}

/// ダイアログを作る関数の、テンプレートの他の引数 (インスタンス・持ち主・手続き・引数)。
type Given = (Hinstance, Hwnd, Va, Param);

/// テンプレートのバイトからダイアログを開く。
///
/// # 契約
/// - 拒む: 壊れたテンプレート、測っていない持ち主、[`create`] の拒むもの
/// - 後: モーダルは持ち主があれば止めてから、ダイアログを作る。モードレスは止めずに作る @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgindirect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
///
/// 篩型で絞らない: 番地と引数はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Mode, Encoding), &[u8], Given) -> Result<Reply, End>)]
fn open(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (mode, encoding): (Mode, Encoding), bytes: &[u8], (instance, owner, dlgproc, param): Given) -> Result<Reply, End> {
    let template = template::parse(bytes).map_err(|_| unsupported(api, User32Case::MalformedDialogTemplate))?;
    let owner = if template.style & super::family::WS_CHILD == 0 {
        owner::owner_of(ctx, owner.0)?
    } else {
        Some(child::parent_of(ctx, api, mode, &template, owner)?)
    };
    // 持ち主のある見えるモードレスの箱は、活性と表示の順を測っていない。
    if mode == Mode::Modeless && owner.is_some() && template.style & (WS_VISIBLE | super::family::WS_CHILD) == WS_VISIBLE {
        return Err(unsupported(api, User32Case::DialogOwner));
    }
    let wide = matches!(encoding, Encoding::Wide);
    let opening = Opening { instance: instance.0, template, owner, dlgproc: dlgproc.get(), param: param.0, mode, wide };
    match mode {
        Mode::Modal => owner::disable_then_create(ctx, opening),
        Mode::Modeless => create(ctx, &opening),
    }
}

/// モジュール `instance` のダイアログの資源 `name` のバイト。無い名前は ERROR_RESOURCE_NAME_NOT_FOUND の答え `missing`。
///
/// # 契約
/// - 拒む: ダイアログの資源の無いモジュール、[`super::rescursor::table_bytes`] の拒むもの
/// - 後: 在ればそのバイト、無い名前は `missing` を返す答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgmodeless::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むところで止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, Hinstance, Va, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn template_resource(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, instance: Hinstance, name: Va, missing: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let read = match encoding {
        Encoding::Ansi => super::rescursor::resource_key(ctx, api, (instance, name))?,
        Encoding::Wide => super::rescursor::wide_resource_key(ctx, api, (instance, name))?,
    };
    let (module, key) = match read {
        Ok(found) => found,
        Err(reply) => return Ok(Err(reply)),
    };
    match ctx.core().resources_of(module) {
        Ok(Some(resources)) if resources.has_kind(&Key::Id(RT_DIALOG)) => {}
        Ok(Some(_) | None) | Err(_) => return Err(unsupported(api, User32Case::ModuleWithoutDialogs)),
    }
    let (_, core, env) = ctx.parts();
    match super::rescursor::table_bytes(core, env, api, module, RT_DIALOG, &key)? {
        Some((_, bytes)) => Ok(Ok(bytes)),
        None => ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, missing).map(Err),
    }
}

/// 様式 `style`・既定の ANSI コードページ `code_page` のダイアログの、テンプレートの書体の名前 `face` で作るフォントの名前。
///
/// Windows 実機 (guest/fontsubst.ja-golden の dialog.* の logical): 932 の DS_SHELLFONT (DS_SETFONT と DS_FIXEDSYS) のダイアログは
/// MS Shell Dlg を MS Shell Dlg 2 に代える。
///
/// # 契約
/// - 後: 932 で DS_SHELLFONT の MS Shell Dlg は MS Shell Dlg 2、他は `face` のまま @kani(user_shell_face) @test(sake::guests fontsubst_matches_japanese_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
fn shell_face(style: u32, face: &[u8], code_page: CodePage) -> &[u8] {
    const SHELL_FONT: u32 = template::DS_SETFONT | DS_FIXEDSYS;
    match code_page {
        CodePage::Japanese if style & SHELL_FONT == SHELL_FONT && face == b"MS Shell Dlg" => b"MS Shell Dlg 2",
        CodePage::Japanese | CodePage::Western => face,
    }
}

/// テンプレートの書体のフォントと、その基準の単位。書体の無いテンプレートはフォントを作らず (番号は 0)、系の書体の基準の単位
/// ([`SYSTEM_BASE_UNITS`]) で置く (Windows 実機 guest/dlgnofont.golden)。
///
/// # 契約
/// - 拒む: 日本語の Windows の書体の無いテンプレート (測っていない)、ANSI でない書体の名前、基準の単位を決められない書体 ([`font_case`]) なら `End`
/// - 後: フォントの番号と基準の単位 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows) @test(sake::guests dlgnofont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
///
/// 篩型で絞らない: テンプレートはどれでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &Template) -> Result<(u32, (i32, i32)), End>)]
fn template_font(ctx: &mut Ctx<'_, '_, User>, template: &Template) -> Result<(u32, (i32, i32)), End> {
    const API: &str = "DialogBoxParamA";
    let code_page = ctx.core().code_page;
    let Some(font) = &template.font else {
        return match code_page {
            CodePage::Western => Ok((0, SYSTEM_UNITS)),
            CodePage::Japanese => Err(unsupported(API, User32Case::DialogWithoutFont)),
        };
    };
    let face = ansi(&font.face, code_page).ok_or(unsupported(API, User32Case::DialogTextNotAnsi))?;
    let handle = super::needs::dialog_font(ctx, font_height(font.points), font.weight, shell_face(template.style, &face, code_page))?;
    let units = super::needs::base_units(ctx, handle).map_err(|error| unsupported(API, font_case(error)))?;
    Ok((handle.0, units))
}

/// W 版で作ったダイアログ `hwnd` の手続きを DefDlgProcW の入口にする。
///
/// # 契約
/// - 拒む: [`super::needs::api_gate`] の拒むもの
/// - 後: ダイアログの手続きが DefDlgProcW の入口 @test(sake::guests dlgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<(), End>)]
fn adopt_wide_proc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let gate = super::needs::api_gate(ctx, Dll::User32, "DefDlgProcW")?;
    ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作ったダイアログが無い"))?.proc_addr = gate;
    Ok(())
}

/// 作ったダイアログ `hwnd` へ WM_SETFONT を送る (フォントの無いダイアログは送らずに次の段へ進む)。
///
/// # 契約
/// - 拒む: ダイアログの手続きが DefDlgProcA でなければ内部の不変条件の違反
/// - 後: 最後のエラーを 0 にして WM_SETFONT を送る答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
fn send_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let font = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?.font;
    let own = control::own_dialog(ctx, hwnd)?.ok_or(state("作ったダイアログの手続きが DefDlgProcA でない"))?;
    // ダイアログを作ると、プロセスで最初の GetSystemMetrics の準備が済み (後の GetSystemMetrics は最後のエラーを変えない)、
    // WM_SETFONT の前に最後のエラーが 0 になる (準備の済んだ後のダイアログでも。Windows 実機 guest/oncedialog.golden)。最初の
    // SM_CXSIZE の準備は、それを済ませる子 ([`Kind::prepares`]) を作るときに済む (guest/dlgfirst.golden)。
    ctx.dll_mut().local.metrics.done(false);
    ctx.set_last_error(WinError::SUCCESS)?;
    // 書体の無いテンプレートのダイアログは WM_SETFONT を受けない (Windows 実機 guest/dlgnofont.golden)。
    if font == 0 {
        let thread = ctx.at().thread;
        return step(ctx, thread, hwnd, DialogStep::Font, 0);
    }
    control::send_dialog(ctx, own, control::WM_SETFONT, font, 0, UserThen::Dialog { hwnd, step: DialogStep::Font }.then())
}

/// テンプレート `template` のダイアログを隠したまま作り、WM_SETFONT を送る。
///
/// テンプレートの書体の基準の単位を決められない理由の、扱わない使い方。
///
/// # 契約
/// - 後: 名前で結びつくフォントが無ければ `DialogFontUnbound`、機械のフォントの寸法を引けなければ `DialogFontUnmeasuredSize`、他は `DialogFontUnsized` @kani(user_dialog_font_case)
#[must_use]
pub(crate) const fn font_case(error: BaseUnitsError) -> User32Case {
    match error {
        BaseUnitsError::Unbound => User32Case::DialogFontUnbound,
        BaseUnitsError::System(_) => User32Case::DialogFontUnmeasuredSize,
        BaseUnitsError::NotFont | BaseUnitsError::Unsized => User32Case::DialogFontUnsized,
    }
}

/// # 契約
/// - 拒む: [`dialog_box_param_a`] のテンプレートの拒むもの
/// - 後: ダイアログを作って WM_SETFONT を送る答え。子は WM_SETFONT の後で作る @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlghelp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
///
/// 篩型で絞らない: 番地と引数はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &Opening) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, User>, opening: &Opening) -> Result<Reply, End> {
    let Opening { instance, template, owner, dlgproc, param, mode, wide } = opening;
    let (instance, owner, dlgproc, param, mode, wide) = (*instance, *owner, *dlgproc, *param, *mode, *wide);
    const API: &str = "DialogBoxParamA";
    let style = template.style;
    if template.menu.is_some() || template.class.is_some() {
        return Err(unsupported(API, User32Case::DialogMenuOrClass));
    }
    if style & super::family::WS_CHILD != 0 {
        return child::create(ctx, opening);
    }
    let lone_help = style & DS_CONTEXTHELP != 0 && style & DS_MODALFRAME == 0;
    if style & 0xFFFF & !DS_MEASURED != 0 || lone_help || template.ex_style != 0 {
        return Err(unsupported(API, User32Case::UnmeasuredDialogStyle));
    }
    let center = style & DS_CENTER != 0;
    let (handle, units) = template_font(ctx, template)?;
    let upper = (style & 0xFFFF_0000 & !WS_VISIBLE) | super::frame::WS_CLIPSIBLINGS;
    let [_, _, width, height] = to_pixels([0, 0, i32::from(template.units.cx), i32::from(template.units.cy)], units);
    let (frame_style, frame_ex) = if matches!(upper & !super::frame::WS_CLIPSIBLINGS, MENU_POPUP | THIN_POPUP) {
        (upper, super::frame::WS_EX_WINDOWEDGE)
    } else {
        let frame = super::frame::placement(API, upper, 0, [0, 0, width.cast_unsigned(), height.cast_unsigned()], super::frame::Desk { area: None, cascade: ctx.dll().desktop.cascade })?;
        (frame.style, frame.ex_style)
    };
    let insets = super::frame::insets(API, super::frame::era(API, ctx.core())?, frame_style, frame_ex, false)?;
    let outer_width = width.saturating_add(insets.border.saturating_mul(2));
    let outer_height = height.saturating_add(insets.top).saturating_add(insets.border);
    let work = super::spi::work_area(ctx.dll().desktop.screen()).ok_or(state("作業の領域"))?;
    if outer_width > work.right.saturating_sub(work.left) || outer_height > work.bottom.saturating_sub(work.top) {
        return Err(unsupported(API, User32Case::DialogLargerThanWorkArea));
    }
    let (left, top) = if center {
        let left = centered(work.left, work.right, outer_width).ok_or(unsupported(API, User32Case::DialogLargerThanWorkArea))?;
        let top = centered(work.top, work.bottom, outer_height).ok_or(unsupported(API, User32Case::DialogLargerThanWorkArea))?;
        (left, top)
    } else {
        // DS_CENTER の無いダイアログは、持ち主のクライアントの左上から (持ち主が無いか DS_ABSALIGN なら画面の左上から) 置く。
        let origin = match owner.filter(|_| style & DS_ABSALIGN == 0) {
            Some(owner) => {
                let client = ctx.dll().window(owner.0).ok_or(state("持ち主が無い"))?.client();
                Point { x: client.left, y: client.top }
            }
            None => Point { x: 0, y: 0 },
        };
        let placing = Placing {
            origin,
            units: Point { x: i32::from(template.units.x), y: i32::from(template.units.y) },
            base: Size { width: units.0, height: units.1 },
            outer: Size { width: outer_width, height: outer_height },
            work,
        };
        let corner = placing.corner().ok_or(unsupported(API, User32Case::DialogLargerThanWorkArea))?;
        (corner.x, corner.y)
    };
    let window = Rect { left, top, right: left.saturating_add(outer_width), bottom: top.saturating_add(outer_height) };
    let client = Rect { left: left.saturating_add(insets.border), top: top.saturating_add(insets.top), right: window.right.saturating_sub(insets.border), bottom: window.bottom.saturating_sub(insets.border) };
    let mut ex_style = frame_ex | WS_EX_CONTROLPARENT;
    if style & DS_MODALFRAME != 0 {
        ex_style |= WS_EX_DLGMODALFRAME;
    }
    if style & DS_CONTEXTHELP != 0 {
        ex_style |= WS_EX_CONTEXTHELP;
    }
    let disabled = match mode {
        Mode::Modal => owner,
        Mode::Modeless => None,
    };
    let modal = Modal { font: handle, units, def_id: 0, focus: None, ended: None, param, owner: disabled, mode, wide, idle_told: false };
    let shape = Shape {
        class: SystemClass::Dialog, style: frame_style | (style & 0xFFFF) | DS_3DLOOK, ex_style, window, client, text: Wide::new(template.title.clone()),
        family: owner.map(|owner| Family::Owned { owner }).absent(Absent::Omitted, Family::Top), role: Role::Dialog(modal),
    };
    let hwnd = insert(ctx, instance, shape)?;
    let entry = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作ったダイアログが無い"))?;
    put_word(&mut entry.extra, DWLP_DLGPROC, dlgproc);
    if wide {
        adopt_wide_proc(ctx, hwnd)?;
    }
    ctx.dll_mut().dialogs.insert(hwnd, template.clone());
    send_font(ctx, hwnd)
}

/// テンプレートの項目の子を全て作る (WM_SETFONT はフォントを覚えるだけと同じ)。
///
/// # 契約
/// - 拒む: 測っていない項目 ([`control::plan`] の拒むもの、追加のバイト、番号の文字) なら `End`
/// - 後: 項目の順に子を作り (コンボボックスは中の Edit も)、既定の押しボタンの番号を覚え、項目の済ませる一度だけの準備を済ませる @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の子を作った後で止まる
fn create_children(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, template: &Template) -> Result<(), End> {
    const API: &str = "DialogBoxParamA";
    let comctl32 = super::needs::comctl32_loaded(ctx);
    let (instance, origin) = ctx.dll().window(hwnd.0).map(|window| (window.instance, (window.client().left, window.client().top))).ok_or(state("ダイアログが無い"))?;
    let modal = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?;
    let (units, font) = (modal.units, modal.font);
    for item in &template.items {
        if !item.data.is_empty() {
            return Err(unsupported(API, User32Case::ControlCreationData));
        }
        let text = match &item.text {
            Name::Text(units) => Wide::new(units.clone()),
            Name::Id(_) => return Err(unsupported(API, User32Case::ControlTextResourceId)),
        };
        let plan = control::plan(&item.class, item.style, item.ex_style, text.is_empty(), comctl32).map_err(|case| unsupported(API, case))?;
        let [x, y, cx, cy] = to_pixels([i32::from(item.units.x), i32::from(item.units.y), i32::from(item.units.cx), i32::from(item.units.cy)], units);
        let (cx, cy) = control::created_size(&plan.kind, cx, cy);
        let (cy, kind) = match plan.kind {
            Kind::ComboBox { list, .. } => (units.1.saturating_add(control::COMBO_EXTRA_HEIGHT), Kind::ComboBox { list, dropped: cy }),
            other @ (Kind::MessageText | Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::Progress { .. } | Kind::RichEdit { .. }) => (cy, other),
        };
        let left = origin.0.saturating_add(x);
        let top = origin.1.saturating_add(y);
        let window = Rect { left, top, right: left.saturating_add(cx), bottom: top.saturating_add(cy) };
        let ex_style = plan.ex_style | WS_EX_NOPARENTNOTIFY;
        let client = inset(window, child_edge(plan.style, ex_style));
        if matches!(kind, Kind::PushButton { default: true, .. }) {
            modal_mut(ctx.dll_mut(), hwnd)?.def_id = item.id;
        }
        let created_error = kind.created_error();
        let prepares = kind.prepares(item.style);
        let combo = matches!(kind, Kind::ComboBox { .. });
        let control_font = if kind.takes_font() { font } else { 0 };
        let (own_text, edit_text) = if combo { (Wide::default(), text) } else { (text, Wide::default()) };
        let shape = Shape {
            class: plan.class, style: plan.style, ex_style, window, client, text: own_text,
            family: Family::Child { parent: hwnd, id: item.id }, role: Role::Control(Control::new(kind, control_font)),
        };
        let child = insert(ctx, instance, shape)?;
        if combo {
            let margin = control::COMBO_EDIT_MARGIN;
            let edit = Rect {
                left: left.saturating_add(margin),
                top: top.saturating_add(margin),
                right: window.right.saturating_sub(margin).saturating_sub(control::SM_CXVSCROLL),
                bottom: window.bottom.saturating_sub(margin),
            };
            let shape = Shape {
                class: SystemClass::Edit, style: control::combo_edit_style(plan.style), ex_style: 0, window: edit, client: edit, text: edit_text,
                family: Family::Child { parent: child, id: control::COMBO_EDIT_ID },
                role: Role::Control(Control::new(Kind::Edit { multiline: false, in_combo: true, selection: sake_user32_core::selection::Selection::default() }, font)),
            };
            insert(ctx, instance, shape)?;
        }
        ctx.dll_mut().local.metrics.control_created(prepares);
        if let Some(error) = created_error {
            ctx.set_last_error(error)?;
        }
    }
    Ok(())
}

/// DialogBoxParamA の続き: 戻ってきたメッセージ `step` の答え `result` を受けて次を送る。
///
/// # 契約
/// - 拒む: 手続きの中で壊されたダイアログ、[`show::start`] の拒むもの、WS_TABSTOP の子の無いダイアログなら `End`
/// - 後: WM_SETFONT の後は子を作って WM_INITDIALOG を送る。WM_INITDIALOG の 0 でない答えは最初の WS_TABSTOP の子をフォーカスの行き先に覚え、プロセスで最初のダイアログなら答えによらず最後のエラーを 0 にし ([`super::frame::MetricsOnce::first_dialog`])、
///   EndDialog が済んでいれば WM_CHANGEUISTATE (UIS_INITIALIZE、0) を送る。その後でダイアログを壊し、EndDialog の値を返す @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 子を作るか壊し始める途中で止まる
/// - 順序: WM_SETFONT → 子 → WM_INITDIALOG → WM_CHANGEUISTATE → 壊す
///
/// 篩型で絞らない: 手続きの答えはどの値でも (0 か否かを見るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, DialogStep, u32) -> Result<Reply, End>)]
pub(crate) fn step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, step: DialogStep, result: u32) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    if modal(ctx.dll(), hwnd).is_none() {
        return Err(unsupported(API, User32Case::DialogDestroyedWhileCreating));
    }
    match step {
        DialogStep::Notified => send_font(ctx, hwnd),
        DialogStep::Font => {
            let template = ctx.dll().dialogs.get(&hwnd).cloned().ok_or(state("ダイアログのテンプレートが無い"))?;
            create_children(ctx, hwnd, &template)?;
            // 子のダイアログ (DS_CONTROL) はフォーカスの行き先を持たず、WM_INITDIALOG の wParam は 0。
            let first = if template.style & super::family::WS_CHILD == 0 {
                first_tab_stop(ctx.dll(), hwnd).ok_or(unsupported(API, User32Case::DialogWithoutTabStop))?.0
            } else {
                0
            };
            let param = modal(ctx.dll(), hwnd).map(|modal| modal.param).absent(Absent::NotFound, 0);
            let own = control::own_dialog(ctx, hwnd)?.ok_or(unsupported(API, User32Case::DialogSubclassed))?;
            control::send_dialog(ctx, own, WM_INITDIALOG, first, param, UserThen::Dialog { hwnd, step: DialogStep::Init }.then())
        }
        DialogStep::Init => {
            let mode = modal(ctx.dll(), hwnd).map(|modal| modal.mode).absent(Absent::NotFound, Mode::Modal);
            // モードレスのダイアログのフォーカスは活性にしてすぐ移すので、覚えない (覚えの無いダイアログは活性になってもフォーカスを当てない)。
            if result != 0 && mode == Mode::Modal {
                let focus = first_tab_stop(ctx.dll(), hwnd);
                modal_mut(ctx.dll_mut(), hwnd)?.focus = focus;
            }
            // プロセスで最初のダイアログは、WM_INITDIALOG の答えがどちらでも、その後で最後のエラーを 0 にする
            // (Windows 実機 guest/dlgcombo.golden・dlgowner.golden)。riched32.dll を先に読み込んでいればしない (dlgfirst.golden)。
            let rich = super::needs::table_loaded(ctx, "riched32");
            if ctx.dll_mut().local.metrics.first_dialog(rich) {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            let child = ctx.dll().window(hwnd.0).is_some_and(|window| window.style & super::family::WS_CHILD != 0);
            if child {
                let template = ctx.dll_mut().dialogs.remove(&hwnd).ok_or(state("ダイアログのテンプレートが無い"))?;
                return child::show(ctx, thread, hwnd, template.style & WS_VISIBLE != 0);
            }
            let state_now = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?;
            if state_now.mode == Mode::Modeless {
                let asked = result != 0 && state_now.ended.is_none();
                let template = ctx.dll_mut().dialogs.remove(&hwnd).ok_or(state("ダイアログのテンプレートが無い"))?;
                return show::modeless(ctx, thread, hwnd, asked, template.style & WS_VISIBLE != 0);
            }
            if state_now.ended.is_none() {
                return show::start(ctx, thread, hwnd);
            }
            let own = control::own_dialog(ctx, hwnd)?.ok_or(unsupported(API, User32Case::DialogSubclassed))?;
            control::send_dialog(ctx, own, WM_CHANGEUISTATE, UIS_INITIALIZE, 0, UserThen::Dialog { hwnd, step: DialogStep::UiState }.then())
        }
        DialogStep::Dispatched => modal::next(ctx, thread, hwnd),
        DialogStep::UiState => {
            let ended = modal(ctx.dll(), hwnd).and_then(|modal| modal.ended).ok_or(state("終わったダイアログの値が無い"))?;
            ctx.dll_mut().dialogs.remove(&hwnd);
            super::destroy::begin_destroy(ctx, hwnd.0, ended)
        }
    }
}

