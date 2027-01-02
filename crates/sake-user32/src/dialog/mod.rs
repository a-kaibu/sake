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
//! 既定の処理 (WM_GETFONT はダイアログのフォント)、0 でなければ WM_INITDIALOG・WM_CTLCOLOR* などは手続きの答えを、他は DWLP_MSGRESULT を返す。

pub(crate) mod checks;
mod open;
mod defdlg;
use sake_user32_core::template::Styles;
use sake_user32_core::insets::placed;
pub(crate) use sake_user32_core::insets::inset;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::guest::Va;
use sake::win::args::Hinstance;
use sake_user32_core::dialog::proc::{DefDlgProcA, DefDlgProcW};
use sake_user32_core::dialog::begin as plan;
pub(super) mod items;
pub(crate) mod modal;
mod end;
pub(crate) use end::{finish_dialog, sheet_dialog};
pub(crate) mod show;
pub(crate) use self::show::painted;
pub use sake_user32_core::dialog::{Base, Units, to_pixels};
use sake::win::kernel32::codepage::ansi;
use sake_user32_core::dialog::font_height;
pub(super) mod message;
pub(super) mod own_class;
pub(super) mod owner;
#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::pe::Key;
use sake::run::CodePage;
use sake::text::Wide;
use sake::win::api::{Api, unsupported};
use crate::then::UserThen;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use kome::ThreadId;
use super::control::{self, SystemClass};
use super::Encoding;
mod child;
mod initialized;
pub(super) mod children;
use super::{Family, Hwnd, Life, Rect, Role};
use sake_user32_core::dialog::window::{TemplateStyle, created, frame_bits, kept_frame};
use sake_user32_core::template::{self, Template};
use sake_geom::{Point, Size};
use sake_gdi32::text::font::BaseUnitsError;

/// ダイアログの関数。
pub static APIS: [Api; 11] = [
    row!(User32, "DialogBoxParamA", step(open::none) DialogBoxParamA, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "DialogBoxParamW", step(open::none) DialogBoxParamW, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "CreateDialogParamW", step(open::none) CreateDialogParamW, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "DialogBoxIndirectParamA", step(open::none) DialogBoxIndirectParamA, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "CreateDialogParamA", step(open::none) CreateDialogParamA, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "CreateDialogIndirectParamA", step(open::none) CreateDialogIndirectParamA, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "CreateDialogIndirectParamW", step(open::none) CreateDialogIndirectParamW, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "DialogBoxIndirectParamW", step(open::none) DialogBoxIndirectParamW, crate::frame::FirstUse::BOTH, loads Unmeasured),
    row!(User32, "EndDialog", step(end::ending) EndDialog, crate::frame::FirstUse::BOTH),
    row!(User32, "DefDlgProcA", step(defdlg::proceeding) DefDlgProcA, crate::frame::FirstUse::BOTH),
    row!(User32, "DefDlgProcW", step(defdlg::proceeding) DefDlgProcW, crate::frame::FirstUse::BOTH),
];

/// RT_DIALOG。
const RT_DIALOG: u16 = 5;
/// DS_FIXEDSYS (DS_SETFONT と一緒に DS_SHELLFONT。[`shell_face`])。
const DS_FIXEDSYS: u32 = 0x0008;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// DWLP_MSGRESULT。
const DWLP_MSGRESULT: usize = 0;
/// WM_INITDIALOG。
const WM_INITDIALOG: u32 = 0x0110;
pub use sake_user32_core::dialog::state::{Modal, Mode};
use sake_user32_core::dialog::state::{Dialogs, dlgproc_offset};
use sake_user32_core::dialog::end::EndDialog;
use sake_user32_core::dialog::open::{CreateDialogIndirectParamA, CreateDialogIndirectParamW, CreateDialogParamA, CreateDialogParamW, DialogBoxIndirectParamA, DialogBoxIndirectParamW, DialogBoxParamA, DialogBoxParamW, Opening};
/// 覚えた基準の単位 (横, 縦)。
const fn base((across, down): (i32, i32)) -> Base {
    Base { across, down }
}
/// 系の書体の基準の単位の横と縦 (GetDialogBaseUnits)。
const SYSTEM_UNITS: (i32, i32) = (8, 16);

/// DialogBoxParamA の続きの段 (戻ってきたメッセージ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum DialogStep {
    /// ダイアログへの WM_SETFONT。
    Font,
    /// WM_INITDIALOG。
    Init,
    /// WM_CHANGEUISTATE。
    UiState,
    /// メッセージの輪が渡したメッセージ。
    Dispatched,
    /// 子のダイアログの親への WM_PARENTNOTIFY。
    Notified,
    /// ゲストのクラスの項目の子への WM_SETFONT。
    ItemFont,
    /// ゲストのクラスの項目の子への WM_GETDLGCODE。
    ItemCode,
}

/// 追加のバイトの `offset` に語 `value` を書く (外なら何もしない)。
#[flux_rs::spec(fn(&mut [u8], usize, u32))]
fn put_word(extra: &mut [u8], offset: usize, value: u32) {
    if let Some(slot) = extra.get_mut(offset..offset.saturating_add(4)) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

impl Dialogs for User {
    fn modal(&self, hwnd: Hwnd) -> Option<&Modal> {
        modal(self, hwnd)
    }
}

/// ダイアログ `hwnd` の状態。
fn modal(user: &User, hwnd: Hwnd) -> Option<&Modal> {
    match user.windows.get(&hwnd).map(|_| user.roles.of(hwnd)) {
        Some(Role::Dialog(modal)) => Some(modal),
        Some(Role::Guest | Role::Derived(_) | Role::Control(_) | Role::Screen) | None => None,
    }
}

/// ダイアログ `hwnd` の変えられる状態。
pub(crate) fn modal_mut(user: &mut User, hwnd: Hwnd) -> Result<&mut Modal, End> {
    match user.roles.of_mut(hwnd) {
        Some(Role::Dialog(modal)) => Ok(modal),
        Some(Role::Guest | Role::Derived(_) | Role::Control(_) | Role::Screen) | None => Err(state("ダイアログが無い")),
    }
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
/// - 失敗: 変えうる ctx — クラスを登録した後で番号が尽きる
#[flux_rs::spec(fn(&mut Ctx<User>, u32, Shape) -> Result<Hwnd, End>)]
pub(crate) fn insert(ctx: &mut Ctx<'_, '_, User>, instance: u32, shape: Shape) -> Result<Hwnd, End> {
    let (atom, proc_addr) = control::ensure_class(ctx, shape.class)?;
    let thread = ctx.at().thread;
    let hwnd = ctx.dll_mut().take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    if let Some(class) = ctx.dll_mut().local.classes.get_mut(&atom) {
        class.windows = class.windows.created();
    }
    let window = sake_user32_core::window::NewWindow {
        atom,
        thread,
        proc_addr,
        style: shape.style,
        ex_style: shape.ex_style,
        instance,
        window: shape.window,
        client: shape.client, visible: shape.style & WS_VISIBLE != 0 && !super::family::listed(shape.family),
        text: shape.text,
        life: Life::Alive,
        family: shape.family,
        children: Vec::new(),
    };
    super::stacking::enter(ctx, hwnd, window, super::roles::Birth { role: shape.role, extra: sake::guest::host_len(shape.class.window_extra()) , cues: sake_user32_core::marks::Cues::default(), size_pending: false });
    if let Family::Child { parent, .. } = shape.family {
        ctx.dll_mut().windows.get_mut(parent).ok_or(state("子の親が無い"))?.children.push(hwnd);
    }
    Ok(hwnd)
}

/// 子の長方形 `rect` の枠の幅 (WS_BORDER は 1、WS_EX_STATICEDGE は 1、WS_EX_CLIENTEDGE は 2 を足す)。
///
/// # 契約
/// - 後: 枠の幅の和 @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
pub(super) const fn child_edge(style: u32, ex_style: u32) -> i32 {
    sake_user32_core::dialog::child_edge(Styles { style, ex_style })
}

/// モジュール `instance` のダイアログの資源 `name` のバイト。無い名前は ERROR_RESOURCE_NAME_NOT_FOUND の答え `missing`。
///
/// # 契約
/// - 拒む: ダイアログの資源の無いモジュール、[`super::rescursor::table_bytes`] の拒むもの
/// - 後: 在ればそのバイト、無い名前は `missing` を返す答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgmodeless::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を読むところで止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, Hinstance, Va, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn template_resource(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, instance: Hinstance, name: Va, missing: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let (module, key) = match super::rescursor::encoded_resource_key(ctx, api, encoding, (instance, name))? {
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
/// - 後: 932 で DS_SHELLFONT の MS Shell Dlg は MS Shell Dlg 2、他は `face` のまま @kani(user_shell_face) @test(sake::guests japan::fontsubst::the_japanese_host_matches_windows)
fn shell_face(style: u32, face: &[u8], code_page: CodePage) -> &[u8] {
    const SHELL_FONT: u32 = template::DS_SETFONT | DS_FIXEDSYS;
    match code_page {
        CodePage::Japanese if style & SHELL_FONT == SHELL_FONT && face == b"MS Shell Dlg" => b"MS Shell Dlg 2",
        CodePage::Japanese | CodePage::Western => face,
    }
}

/// テンプレートの書体のフォントと、その基準の単位。書体の無いテンプレートはフォントを作らず (番号は 0)、系の書体の基準の単位
/// (横 8、縦 16) で置く (Windows 実機 guest/dlgnofont.golden)。
///
/// # 契約
/// - 拒む: 日本語の Windows の書体の無いテンプレート (測っていない)、ANSI でない書体の名前、基準の単位を決められない書体 ([`font_case`]) なら `End`
/// - 後: フォントの番号と基準の単位 @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows) @test(sake::guests dlgnofont::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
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
/// - 拒む: [`super::control::dialog_proc_gate`] の拒むもの
/// - 後: ダイアログの手続きが DefDlgProcW の入口 @test(sake::guests dlgwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<(), End>)]
pub(crate) fn adopt_wide_proc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let gate = super::control::dialog_proc_gate(ctx, Encoding::Wide)?;
    ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("作ったダイアログが無い"))?.proc_addr = gate;
    Ok(())
}

/// 作ったダイアログ `hwnd` へ WM_SETFONT を送る (フォントの無いダイアログは送らずに次の段へ進む)。
///
/// # 契約
/// - 拒む: ダイアログの手続きが DefDlgProcA でなければ内部の不変条件の違反
/// - 後: 最後のエラーを 0 にして WM_SETFONT を送る答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で止まる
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
/// - 拒む: [`sake_user32_core::dialog::open::DialogBoxParamA`] のテンプレートの拒むもの
/// - 後: ダイアログを作って WM_SETFONT を送る答え。子は WM_SETFONT の後で作る @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlghelp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &Opening) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, User>, opening: &Opening) -> Result<Reply, End> {
    let Opening { instance, template, owner, dlgproc, param, width: caller, mode, encoding } = opening;
    let (instance, dlgproc, param, caller, mode, encoding) = (*instance, *dlgproc, *param, *caller, *mode, *encoding);
    const API: &str = "DialogBoxParamA";
    let style = template.style;
    if style & super::family::WS_CHILD != 0 {
        return child::create(ctx, opening);
    }
    let (handle, units) = template_font(ctx, template)?;
    let upper = frame_bits(style);
    let [_, _, width, height] = to_pixels(Units { x: 0, y: 0, cx: i32::from(template.units.cx), cy: i32::from(template.units.cy) }, base(units));
    let (frame_style, frame_ex) = if let Some(edge) = kept_frame(upper) {
        (upper, edge)
    } else {
        let frame = super::frame::placement(API, Styles { style: upper, ex_style: 0 }, super::frame::Given { x: 0, y: 0, cx: width.cast_unsigned(), cy: height.cast_unsigned() }, super::frame::Desk { area: None, cascade: ctx.dll().desktop.cascade })?;
        (frame.style, frame.ex_style)
    };
    let insets = super::frame::insets(API, super::frame::era(API, ctx.core())?, Styles { style: frame_style, ex_style: frame_ex }, false)?;
    let outer = insets.outer(Size { width, height });
    let work = super::spi::work_area(ctx.dll().desktop.screen()).ok_or(state("作業の領域"))?;
    let owner_at = match *owner {
        Some(owner) => {
            let client = ctx.dll().window(owner.0).ok_or(state("持ち主が無い"))?.client();
            Some(Point { x: client.left, y: client.top })
        }
        None => None,
    };
    let at = plan::position(plan::Spot {
        style,
        owner: owner_at,
        units: Point { x: i32::from(template.units.x), y: i32::from(template.units.y) },
        base: Size { width: units.0, height: units.1 },
        outer,
        work,
    })
    .map_err(|case| unsupported(API, case))?;
    let window = placed(at, outer);
    let client = insets.inner(window);
    let made = created(Styles { style: frame_style, ex_style: frame_ex }, TemplateStyle(Styles { style, ex_style: template.ex_style }));
    let disabled = match mode {
        Mode::Modal | Mode::Sheet => *owner,
        Mode::Modeless => None,
    };
    let modal = Modal { font: handle, units, def_id: 0, def_chosen: false, focus: None, ended: None, owner: disabled, mode, encoding, idle_told: false };
    let shape = Shape {
        class: SystemClass::Dialog, style: made.style, ex_style: made.ex_style, window, client, text: Wide::new(template.title.clone()),
        family: owner.map(|owner| Family::Owned { owner }).absent(Absent::Omitted, Family::Top), role: Role::Dialog(modal),
    };
    let hwnd = insert(ctx, instance, shape)?;
    put_word(ctx.dll_mut().words.extra_mut(hwnd), dlgproc_offset(caller), dlgproc);
    if encoding == Encoding::Wide {
        adopt_wide_proc(ctx, hwnd)?;
    }
    modal::register(ctx, hwnd, template.clone(), param)?;
    send_font(ctx, hwnd)
}

/// 子を全て作ったダイアログ `hwnd` へ WM_INITDIALOG を送る。
///
/// # 契約
/// - 拒む: WS_TABSTOP の子の無いダイアログか、DefDlgProcA でない手続きなら `End`
/// - 後: 最初の WS_TABSTOP の子 (子のダイアログは 0) を wParam にした WM_INITDIALOG を送る答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 手続きを呼ぶ用意の後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
fn init(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    let (style, param) = ctx.dll().dialogs.get(&hwnd).map(|(template, _, param)| (template.style, *param)).ok_or(state("ダイアログのテンプレートが無い"))?;
    let init = plan::initial(ctx.dll(), hwnd, style, param).map_err(|case| unsupported(API, case))?;
    let own = control::own_dialog(ctx, hwnd)?.ok_or(unsupported(API, User32Case::DialogSubclassed))?;
    control::send_dialog_exact(ctx, own, WM_INITDIALOG, init.wparam, init.lparam, UserThen::Dialog { hwnd, step: DialogStep::Init }.then())
}

/// DialogBoxParamA の続き: 戻ってきたメッセージ `step` の答え `result` を受けて次を送る。
///
/// # 契約
/// - 拒む: 手続きの中で壊されたダイアログ、[`show::start`] の拒むもの、WS_TABSTOP の子の無いダイアログなら `End`
/// - 後: WM_SETFONT の後は子を作って WM_INITDIALOG を送る。WM_INITDIALOG の 0 でない答えは最初の WS_TABSTOP の子をフォーカスの行き先に覚え、プロセスで最初のダイアログなら答えによらず最後のエラーを 0 にし ([`super::frame::MetricsOnce::first_dialog`])、
///   EndDialog が済んでいれば WM_CHANGEUISTATE (UIS_INITIALIZE、0) を送る。その後でダイアログを壊し、EndDialog の値を返す @test(sake::guests dialog::the_default_host_matches_windows)
/// - 順序: WM_SETFONT → 子 → WM_INITDIALOG → WM_CHANGEUISTATE → 壊す
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, DialogStep, u32) -> Result<Reply, End>)]
pub(crate) fn step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, step: DialogStep, result: u32) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    if modal(ctx.dll(), hwnd).is_none() {
        return Err(unsupported(API, User32Case::DialogDestroyedWhileCreating));
    }
    match step {
        DialogStep::Notified => send_font(ctx, hwnd),
        DialogStep::Font => children::fill(ctx, hwnd, 0),
        DialogStep::ItemFont => children::ask_code(ctx, hwnd),
        DialogStep::ItemCode => children::resumed(ctx, hwnd, result),
        DialogStep::Init => initialized::initialized(ctx, thread, hwnd, result),
        DialogStep::Dispatched => modal::next(ctx, thread, hwnd),
        DialogStep::UiState => {
            let ended = modal(ctx.dll(), hwnd).and_then(|modal| modal.ended).ok_or(state("終わったダイアログの値が無い"))?;
            ctx.dll_mut().dialogs.remove(&hwnd);
            super::destroy::begin_destroy(ctx, hwnd.0, sake::win::step::MessageAnswer::from_halves(ended))
        }
    }
}

