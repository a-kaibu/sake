//! ダイアログ (user32 の DialogBoxParamA・EndDialog・DefDlgProcA・ダイアログの項目の関数) と、そのテンプレートの解釈 ([`template`])。
//!
//! Windows 実機 (guest/dialog.golden) で測った DialogBoxParamA の順:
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

pub mod template;
#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::run::CodePage;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, state};
use kome::ThreadId;
use super::control::{self, Control, Kind, SystemClass};
use super::seq::{Check, Done, Param, Send, Step, WindowPos};
use super::{Family, Hwnd, Life, Rect, Role, Window};
use template::{Name, Template};

/// ダイアログの関数。
pub static APIS: [Api; 9] = [
    api!(User32, "DialogBoxParamA", dialog_box_param_a),
    api!(User32, "EndDialog", end_dialog),
    api!(User32, "DefDlgProcA", def_dlg_proc_a),
    api!(User32, "GetDlgItem", get_dlg_item),
    api!(User32, "SetDlgItemTextA", set_dlg_item_text_a),
    api!(User32, "GetDlgItemTextA", get_dlg_item_text_a),
    api!(User32, "SendDlgItemMessageA", send_dlg_item_message_a),
    api!(User32, "MapDialogRect", map_dialog_rect),
    api!(User32, "GetDialogBaseUnits", get_dialog_base_units),
];

/// RT_DIALOG。
const RT_DIALOG: u16 = 5;
/// DS_3DLOOK。
const DS_3DLOOK: u32 = 0x0004;
/// DS_MODALFRAME。
const DS_MODALFRAME: u32 = 0x0080;
/// DS_CENTER。
const DS_CENTER: u32 = 0x0800;
/// 測ったダイアログの様式 (DS_3DLOOK・DS_SETFONT・DS_MODALFRAME・DS_CENTER)。
const DS_MEASURED: u32 = DS_3DLOOK | template::DS_SETFONT | DS_MODALFRAME | DS_CENTER;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_TABSTOP。
const WS_TABSTOP: u32 = 0x0001_0000;
/// WS_EX_DLGMODALFRAME。
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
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
/// WM_NCDESTROY。
const WM_NCDESTROY: u32 = 0x0082;
/// WM_CHANGEUISTATE。
const WM_CHANGEUISTATE: u32 = 0x0127;
/// UIS_INITIALIZE。
const UIS_INITIALIZE: u32 = 3;
/// DM_GETDEFID。
const DM_GETDEFID: u32 = 0x0400;
/// DC_HASDEFID。
const DC_HASDEFID: u32 = 0x534B;
/// EndDialog が隠す SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
const SWP_END: u32 = 0x0097;
/// 画面の縦の論理の点の数 (LOGPIXELSY)。
const LOGPIXELSY: i32 = 96;
/// GetDialogBaseUnits (系の書体の 8 × 16。Windows 実機 guest/dialog.golden の base.units)。
const SYSTEM_BASE_UNITS: u32 = 0x0010_0008;

/// ダイアログの状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modal {
    /// テンプレートの書体のフォント (DS_SETFONT)。
    pub font: u32,
    /// 基準の単位 (横、縦)。
    pub units: (i32, i32),
    /// 既定の押しボタンの番号 (無ければ 0)。
    pub def_id: u32,
    /// 見せたときにフォーカスを移す子。
    pub focus: Option<Hwnd>,
    /// EndDialog の値 (まだなら `None`)。
    pub ended: Option<u32>,
    /// WM_INITDIALOG の引数。
    pub param: u32,
}

/// DialogBoxParamA の続きの段 (戻ってきたメッセージ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogStep {
    /// ダイアログへの WM_SETFONT。
    Font,
    /// WM_INITDIALOG。
    Init,
    /// WM_CHANGEUISTATE。
    UiState,
}

/// MulDiv (`a` × `b` ÷ `c` を半分は 0 から遠い方へ丸める。`c` が 0 か 32 ビットを超えれば -1)。
///
/// # 契約
/// - 後: Windows の MulDiv と同じ丸めの商 (`c` が 0 か商が 32 ビットを超えれば -1) @test(mul_div_rounds_halves_away_from_zero) @kani(user_dialog_mul_div_rounds)
///
/// 篩型で絞らない: 値はどの値でも (64 ビットで計算する)
#[flux_rs::spec(fn(i32, i32, i32) -> i32)]
#[must_use]
pub fn mul_div(a: i32, b: i32, c: i32) -> i32 {
    if c == 0 {
        return -1;
    }
    let product = i64::from(a).saturating_mul(i64::from(b));
    let divisor = i64::from(c);
    let half = divisor.abs() / 2;
    let rounded = if (product < 0) == (divisor < 0) { product.saturating_add(half) / divisor } else { product.saturating_sub(half) / divisor };
    i32::try_from(rounded).unwrap_or(-1)
}

/// ダイアログの単位 (x, y, cx, cy) を基準の単位 `units` で画素にする (各々を MulDiv。横は 4、縦は 8 で割る)。
///
/// # 契約
/// - 後: x と cx は MulDiv(値, 横, 4)、y と cy は MulDiv(値, 縦, 8) (Windows 実機 guest/dialog.golden の map と子の rect) @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_dialog_units_to_pixels)
///
/// 篩型で絞らない: 値はどの値でも (MulDiv で計算する)
#[flux_rs::spec(fn([i32; 4], (i32, i32)) -> [i32; 4])]
#[must_use]
pub fn to_pixels([x, y, cx, cy]: [i32; 4], (across, down): (i32, i32)) -> [i32; 4] {
    [mul_div(x, across, 4), mul_div(y, down, 8), mul_div(cx, across, 4), mul_div(cy, down, 8)]
}

/// 大きさ `size` の箱を範囲 `low`..`high` の真ん中に置いた左端 (Windows 実機 guest/dialog.golden の center_dx: 割り算は切り捨て)。
///
/// # 契約
/// - 後: `low` + (`high` - `low` - `size`) / 2 (0 へ向けて切り捨て) @kani(user_dialog_centered)
///
/// 篩型で絞らない: 値はどの値でも (折り返さずに計算する)
#[flux_rs::spec(fn(i32, i32, i32) -> i32)]
#[must_use]
pub fn centered(low: i32, high: i32, size: i32) -> i32 {
    let room = i64::from(high).saturating_sub(i64::from(low)).saturating_sub(i64::from(size));
    i32::try_from(i64::from(low).saturating_add(room / 2)).unwrap_or(low)
}

/// テンプレートの書体のポイントの LOGFONT の高さ (-MulDiv(ポイント, LOGPIXELSY, 72))。
///
/// # 契約
/// - 後: 8 ポイントは -11 (Windows 実機 guest/dialog.golden の font.height) @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
fn font_height(points: u16) -> i32 {
    mul_div(i32::from(points), LOGPIXELSY, 72).saturating_neg()
}

/// UTF-16 の文字列を設定の code page (ANSI) のバイトにする。
///
/// # 契約
/// - 拒む: 1252 の ASCII でない文字、932 の文字の無い字なら `None`
/// - 後: ASCII はそのまま、932 は WideCharToMultiByte(932) の厳密な変換のバイト @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(CodePage, &[u16]) -> Option<Vec<u8>>)]
fn ansi(code_page: CodePage, units: &[u16]) -> Option<Vec<u8>> {
    if units.iter().all(|unit| *unit < 0x80) {
        return Some(units.iter().map(|unit| u8::try_from(*unit).unwrap_or(0)).collect());
    }
    match code_page {
        CodePage::Western => None,
        CodePage::Japanese => {
            let filled = crate::win::kernel32::codepage::encode_into(units, false, b'?', None);
            (!filled.used).then_some(filled.bytes)
        }
    }
}

/// 追加のバイトの `offset` の語。
///
/// # 契約
/// - 後: 4 バイトが追加のバイトの中ならその小さい端の語、外なら 0
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], usize) -> u32)]
fn extra_word(extra: &[u8], offset: usize) -> u32 {
    extra.get(offset..offset.saturating_add(4)).and_then(|bytes| bytes.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// 追加のバイトの `offset` に語 `value` を書く (外なら何もしない)。
///
/// # 契約
/// - 後: 4 バイトが追加のバイトの中なら `value` の小さい端
/// - 変える: extra
fn put_word(extra: &mut [u8], offset: usize, value: u32) {
    if let Some(slot) = extra.get_mut(offset..offset.saturating_add(4)) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

/// ダイアログ `hwnd` の状態。
///
/// # 契約
/// - 後: ダイアログならその状態、他は `None`
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<&Modal>)]
fn modal(user: &User, hwnd: Hwnd) -> Option<&Modal> {
    match user.windows.get(&hwnd).map(|window| &window.role) {
        Some(Role::Dialog(modal)) => Some(modal),
        Some(Role::Guest | Role::Control(_)) | None => None,
    }
}

/// ダイアログ `hwnd` の変えられる状態。
///
/// # 契約
/// - 拒む: ダイアログでなければ内部の不変条件の違反
/// - 後: その状態
fn modal_mut(user: &mut User, hwnd: Hwnd) -> Result<&mut Modal, End> {
    match user.windows.get_mut(&hwnd).map(|window| &mut window.role) {
        Some(Role::Dialog(modal)) => Ok(modal),
        Some(Role::Guest | Role::Control(_)) | None => Err(state("ダイアログが無い")),
    }
}

/// 親 `parent` の、番号 `id` の (直の) 子。
///
/// # 契約
/// - 後: 子の並びの順で最初の、番号が `id` の子 (無ければ `None`) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32) -> Option<Hwnd>)]
fn child_by_id(user: &User, parent: Hwnd, id: u32) -> Option<Hwnd> {
    let window = user.windows.get(&parent)?;
    window.children.iter().copied().find(|child| user.windows.get(child).is_some_and(|entry| entry.family == Family::Child { parent, id }))
}

/// ダイアログの最初の WS_TABSTOP の子 (WS_VISIBLE があり WS_DISABLED が無いもの)。
///
/// # 契約
/// - 後: 子の並びの順で最初の、WS_TABSTOP と WS_VISIBLE があり WS_DISABLED が無い子 (Windows 実機 guest/dialog.golden の init.wparam) @test(sake::guests dialog::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<Hwnd>)]
fn first_tab_stop(user: &User, hwnd: Hwnd) -> Option<Hwnd> {
    let window = user.windows.get(&hwnd)?;
    window.children.iter().copied().find(|child| {
        user.windows.get(child).is_some_and(|entry| entry.style & (WS_TABSTOP | WS_VISIBLE | super::family::WS_DISABLED) == WS_TABSTOP | WS_VISIBLE)
    })
}

/// ホストが作るウィンドウの形。
struct Shape {
    class: SystemClass,
    style: u32,
    ex_style: u32,
    window: Rect,
    client: Rect,
    text: Vec<u8>,
    family: Family,
    role: Role,
}

/// ホストの手続きのウィンドウを作って登録する (作成のメッセージは送らない)。子なら親の子の並びの終わりに足す。
///
/// # 契約
/// - 拒む: ウィンドウの番号が尽きれば `Limit`、境界の入口が尽きれば内部の不変条件の違反
/// - 後: 生きた (作り終えた) 新しいウィンドウを登録し、クラスのウィンドウの数を足してハンドルを返す @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスを登録した後で番号が尽きる
fn insert(ctx: &mut Ctx<'_, '_, User>, instance: u32, shape: Shape) -> Result<Hwnd, End> {
    let (atom, proc_addr) = control::ensure_class(ctx, shape.class)?;
    let thread = ctx.at().thread;
    let hwnd = ctx.dll_mut().take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    if let Some(class) = ctx.dll_mut().classes.get_mut(&atom) {
        class.windows = class.windows.saturating_add(1);
    }
    let window = Window {
        atom,
        thread,
        proc_addr,
        style: shape.style,
        ex_style: shape.ex_style,
        instance,
        window: shape.window,
        client: shape.client,
        text: shape.text,
        user_data: 0,
        extra: vec![0; crate::guest::host_len(shape.class.window_extra())],
        life: Life::Alive,
        visible: shape.style & WS_VISIBLE != 0 && shape.family != Family::Top,
        update: crate::win::gdi32::surface::Region::default(),
        erase: false,
        unerased: false,
        surface: Vec::new(),
        drawn: false,
        size_pending: false,
        props: Vec::new(),
        menu: None,
        big_icon: 0,
        system_menu: None,
        frame_changed: false,
        family: shape.family,
        children: Vec::new(),
        role: shape.role,
    };
    ctx.dll_mut().windows.insert(hwnd, window);
    if let Family::Child { parent, .. } = shape.family {
        ctx.dll_mut().windows.get_mut(&parent).ok_or(state("子の親が無い"))?.children.push(hwnd);
    }
    Ok(hwnd)
}

/// 子の長方形 `rect` の枠の幅 (WS_BORDER は 1、WS_EX_STATICEDGE は 1、WS_EX_CLIENTEDGE は 2 を足す)。
///
/// # 契約
/// - 後: 枠の幅の和 @test(sake::guests dialog::the_default_host_matches_windows)
#[must_use]
const fn child_edge(style: u32, ex_style: u32) -> i32 {
    let mut edge = 0;
    if style & control::WS_BORDER != 0 {
        edge += 1;
    }
    if ex_style & control::WS_EX_STATICEDGE != 0 {
        edge += 1;
    }
    if ex_style & control::WS_EX_CLIENTEDGE != 0 {
        edge += 2;
    }
    edge
}

/// 長方形 `rect` を各辺から `edge` だけ縮めたもの (潰れれば幅か高さが 0)。
///
/// # 契約
/// - 後: 内側の長方形 (右と下は左と上より小さくならない)
#[must_use]
fn inset(rect: Rect, edge: i32) -> Rect {
    let left = rect.left.saturating_add(edge);
    let top = rect.top.saturating_add(edge);
    Rect { left, top, right: rect.right.saturating_sub(edge).max(left), bottom: rect.bottom.saturating_sub(edge).max(top) }
}

/// # 契約
/// - 拒む: 持ち主のあるダイアログ、NULL のモジュール、ダイアログの資源の無いモジュール、壊れたテンプレート、測っていない様式・拡張の様式・メニュー・クラス・書体の無いテンプレート、
///   メモリのフォントでない書体、作業の領域より大きいダイアログなら `End`
/// - 後: 無い名前は ERROR_RESOURCE_NAME_NOT_FOUND で -1。他はダイアログを隠したまま作り、WM_SETFONT を送る (続きは [`step`]) @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか、フォントを作った後で止まる
/// - 順序: 資源を引く → フォント → ダイアログを作る → WM_SETFONT
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn dialog_box_param_a(ctx: &mut Ctx<'_, '_, User>, (instance, name, owner, dlgproc, param): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    if owner != 0 {
        return Err(unsupported(API, User32Case::DialogOwner));
    }
    if instance == 0 {
        return Err(unsupported(API, User32Case::NullInstanceDialog));
    }
    let (module, key) = match super::rescursor::resource_key(ctx, API, [instance, name])? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    match ctx.core().resources_of(module) {
        Ok(Some(resources)) if resources.has_kind(&Key::Id(RT_DIALOG)) => {}
        Ok(Some(_) | None) | Err(_) => return Err(unsupported(API, User32Case::ModuleWithoutDialogs)),
    }
    let (_, core, env) = ctx.parts();
    let Some(bytes) = super::rescursor::table_bytes(core, env, API, module, RT_DIALOG, &key)? else {
        return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, u32::MAX);
    };
    let template = template::parse(&bytes).map_err(|_| unsupported(API, User32Case::MalformedDialogTemplate))?;
    create(ctx, instance, &template, dlgproc, param)
}

/// テンプレート `template` のダイアログを隠したまま作り、WM_SETFONT を送る。
///
/// # 契約
/// - 拒む: [`dialog_box_param_a`] のテンプレートの拒むもの
/// - 後: ダイアログを作って WM_SETFONT を送る答え。子は WM_SETFONT の後で作る @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — フォントを作った後で止まる
fn create(ctx: &mut Ctx<'_, '_, User>, instance: u32, template: &Template, dlgproc: u32, param: u32) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    let style = template.style;
    if template.menu.is_some() || template.class.is_some() {
        return Err(unsupported(API, User32Case::DialogMenuOrClass));
    }
    if style & 0xFFFF & !DS_MEASURED != 0 || style & DS_CENTER == 0 || template.ex_style != 0 {
        return Err(unsupported(API, User32Case::UnmeasuredDialogStyle));
    }
    let Some(font) = &template.font else {
        return Err(unsupported(API, User32Case::DialogWithoutFont));
    };
    let code_page = ctx.core().code_page;
    let face = ansi(code_page, &font.face).ok_or(unsupported(API, User32Case::DialogTextNotAnsi))?;
    let title = ansi(code_page, &template.title).ok_or(unsupported(API, User32Case::DialogTextNotAnsi))?;
    let handle = super::needs::dialog_font(ctx, font_height(font.points), u32::from(font.weight.unwrap_or(400)), &face)?;
    let (across, down) = super::needs::base_units(ctx, handle).map_err(|_| unsupported(API, User32Case::DialogFontNotMemoryFont))?;
    let units = (i32::try_from(across).unwrap_or(0), i32::try_from(down).unwrap_or(0));
    let upper = (style & 0xFFFF_0000 & !WS_VISIBLE) | super::frame::WS_CLIPSIBLINGS;
    let [_, _, width, height] = to_pixels([0, 0, i32::from(template.units.cx), i32::from(template.units.cy)], units);
    let frame = super::frame::placement(upper, 0, [0, 0, width.cast_unsigned(), height.cast_unsigned()])?;
    let insets = super::frame::insets(API, frame.style, frame.ex_style, false)?;
    let outer_width = width.saturating_add(insets.border.saturating_mul(2));
    let outer_height = height.saturating_add(insets.top).saturating_add(insets.border);
    let work = super::spi::work_area().ok_or(state("作業の領域"))?;
    if outer_width > work.right.saturating_sub(work.left) || outer_height > work.bottom.saturating_sub(work.top) {
        return Err(unsupported(API, User32Case::DialogLargerThanWorkArea));
    }
    let left = centered(work.left, work.right, outer_width);
    let top = centered(work.top, work.bottom, outer_height);
    let window = Rect { left, top, right: left.saturating_add(outer_width), bottom: top.saturating_add(outer_height) };
    let client = Rect { left: left.saturating_add(insets.border), top: top.saturating_add(insets.top), right: window.right.saturating_sub(insets.border), bottom: window.bottom.saturating_sub(insets.border) };
    let ex_style = frame.ex_style | WS_EX_CONTROLPARENT | if style & DS_MODALFRAME != 0 { WS_EX_DLGMODALFRAME } else { 0 };
    let modal = Modal { font: handle.0, units, def_id: 0, focus: None, ended: None, param };
    let shape = Shape {
        class: SystemClass::Dialog, style: frame.style | (style & 0xFFFF) | DS_3DLOOK, ex_style, window, client, text: title,
        family: Family::Top, role: Role::Dialog(modal),
    };
    let hwnd = insert(ctx, instance, shape)?;
    let entry = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("作ったダイアログが無い"))?;
    put_word(&mut entry.extra, DWLP_DLGPROC, dlgproc);
    ctx.dll_mut().dialogs.insert(hwnd, template.clone());
    super::api::send(ctx, hwnd, control::WM_SETFONT, Arg::Value(handle.0), Arg::Value(0), Then::Dialog { hwnd, step: DialogStep::Font })
}

/// テンプレートの項目の子を全て作る (WM_SETFONT はフォントを覚えるだけと同じ)。
///
/// # 契約
/// - 拒む: 測っていない項目 ([`control::plan`] の拒むもの、追加のバイト、番号の文字) なら `End`
/// - 後: 項目の順に子を作り (コンボボックスは中の Edit も)、既定の押しボタンの番号を覚える @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の子を作った後で止まる
fn create_children(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, template: &Template) -> Result<(), End> {
    const API: &str = "DialogBoxParamA";
    let comctl32 = super::needs::comctl32_loaded(ctx);
    let code_page = ctx.core().code_page;
    let (instance, origin) = ctx.dll().window(hwnd.0).map(|window| (window.instance, (window.client.left, window.client.top))).ok_or(state("ダイアログが無い"))?;
    let modal = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?;
    let (units, font) = (modal.units, modal.font);
    for item in &template.items {
        if !item.data.is_empty() {
            return Err(unsupported(API, User32Case::ControlCreationData));
        }
        let text = match &item.text {
            Name::Text(units) => ansi(code_page, units).ok_or(unsupported(API, User32Case::DialogTextNotAnsi))?,
            Name::Id(_) => return Err(unsupported(API, User32Case::ControlTextResourceId)),
        };
        let plan = control::plan(&item.class, item.style, item.ex_style, text.is_empty(), comctl32).map_err(|case| unsupported(API, case))?;
        let [x, y, cx, cy] = to_pixels([i32::from(item.units.x), i32::from(item.units.y), i32::from(item.units.cx), i32::from(item.units.cy)], units);
        let (cx, cy) = control::created_size(&plan.kind, cx, cy);
        let (cy, kind) = match plan.kind {
            Kind::ComboBox { items, .. } => (units.1.saturating_add(control::COMBO_EXTRA_HEIGHT), Kind::ComboBox { items, dropped: cy }),
            other => (cy, other),
        };
        let left = origin.0.saturating_add(x);
        let top = origin.1.saturating_add(y);
        let window = Rect { left, top, right: left.saturating_add(cx), bottom: top.saturating_add(cy) };
        let ex_style = plan.ex_style | WS_EX_NOPARENTNOTIFY;
        let client = inset(window, child_edge(plan.style, ex_style));
        if let Kind::PushButton { default: true } = kind {
            modal_mut(ctx.dll_mut(), hwnd)?.def_id = item.id;
        }
        let combo = matches!(kind, Kind::ComboBox { .. });
        let control_font = if kind.takes_font() { font } else { 0 };
        let (own_text, edit_text) = if combo { (Vec::new(), text) } else { (text, Vec::new()) };
        let shape = Shape {
            class: plan.class, style: plan.style, ex_style, window, client, text: own_text,
            family: Family::Child { parent: hwnd, id: item.id }, role: Role::Control(Control { kind, font: control_font }),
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
                role: Role::Control(Control { kind: Kind::Edit { multiline: false, in_combo: true }, font }),
            };
            insert(ctx, instance, shape)?;
        }
    }
    Ok(())
}

/// DialogBoxParamA の続き: 戻ってきたメッセージ `step` の答え `result` を受けて次を送る。
///
/// # 契約
/// - 拒む: 手続きの中で壊されたダイアログ、WM_INITDIALOG の後で終わっていない (見せる) ダイアログ、WS_TABSTOP の子の無いダイアログなら `End`
/// - 後: WM_SETFONT の後は子を作って WM_INITDIALOG を送る。WM_INITDIALOG の 0 でない答えは最初の WS_TABSTOP の子をフォーカスの行き先に覚え、
///   EndDialog が済んでいれば WM_CHANGEUISTATE (UIS_INITIALIZE、0) を送る。その後でダイアログを壊し、EndDialog の値を返す @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 子を作るか壊し始める途中で止まる
/// - 順序: WM_SETFONT → 子 → WM_INITDIALOG → WM_CHANGEUISTATE → 壊す
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, DialogStep, u32) -> Result<Reply, End>)]
pub(crate) fn step(ctx: &mut Ctx<'_, '_, User>, _thread: ThreadId, hwnd: Hwnd, step: DialogStep, result: u32) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    if modal(ctx.dll(), hwnd).is_none() {
        return Err(unsupported(API, User32Case::DialogDestroyedWhileCreating));
    }
    match step {
        DialogStep::Font => {
            let template = ctx.dll().dialogs.get(&hwnd).cloned().ok_or(state("ダイアログのテンプレートが無い"))?;
            create_children(ctx, hwnd, &template)?;
            let first = first_tab_stop(ctx.dll(), hwnd).ok_or(unsupported(API, User32Case::DialogWithoutTabStop))?;
            let param = modal(ctx.dll(), hwnd).map_or(0, |modal| modal.param);
            super::api::send(ctx, hwnd, WM_INITDIALOG, Arg::Value(first.0), Arg::Value(param), Then::Dialog { hwnd, step: DialogStep::Init })
        }
        DialogStep::Init => {
            if result != 0 {
                let focus = first_tab_stop(ctx.dll(), hwnd);
                modal_mut(ctx.dll_mut(), hwnd)?.focus = focus;
            }
            if modal(ctx.dll(), hwnd).and_then(|modal| modal.ended).is_none() {
                return Err(unsupported(API, User32Case::DialogShow));
            }
            super::api::send(ctx, hwnd, WM_CHANGEUISTATE, Arg::Value(UIS_INITIALIZE), Arg::Value(0), Then::Dialog { hwnd, step: DialogStep::UiState })
        }
        DialogStep::UiState => {
            let ended = modal(ctx.dll(), hwnd).and_then(|modal| modal.ended).ok_or(state("終わったダイアログの値が無い"))?;
            ctx.dll_mut().dialogs.remove(&hwnd);
            super::api::begin_destroy(ctx, hwnd.0, ended)
        }
    }
}

/// # 契約
/// - 拒む: ダイアログでないウィンドウか、見えるダイアログなら `End`
/// - 後: 値を覚え (二度目は上書き)、SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING を送って TRUE (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn end_dialog(ctx: &mut Ctx<'_, '_, User>, (hwnd, result): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "EndDialog";
    let at = ctx.at();
    if let Err(reply) = super::api::window_or_fail(ctx, hwnd, FALSE)? {
        return Ok(reply);
    }
    let handle = Hwnd(hwnd);
    if modal(ctx.dll(), handle).is_none() {
        return Err(unsupported(API, User32Case::EndNonDialog));
    }
    if super::family::shown(ctx.dll(), handle) {
        return Err(unsupported(API, User32Case::EndVisibleDialog));
    }
    modal_mut(ctx.dll_mut(), handle)?.ended = Some(result);
    let pos = Param::Pos(WindowPos { hwnd: handle, after: 0, rect: [0; 4], flags: SWP_END });
    let steps = vec![Step::Send(Send { hwnd: handle, message: super::input::WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: pos, check: Check::Nothing })];
    super::seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// # 契約
/// - 拒む: ダイアログでないウィンドウなら `End`
/// - 後: DWLP_MSGRESULT を 0 にし、DWLP_DLGPROC の手続きがあれば呼んで [`def_dlg_returned`] へ続ける。無ければ既定の処理 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の処理の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn def_dlg_proc_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let handle = Hwnd(hwnd);
    if modal(ctx.dll(), handle).is_none() {
        return Err(unsupported("DefDlgProcA", User32Case::DefDlgNonDialog));
    }
    let window = ctx.dll_mut().windows.get_mut(&handle).ok_or(state("ダイアログが無い"))?;
    put_word(&mut window.extra, DWLP_MSGRESULT, 0);
    let dlgproc = extra_word(&window.extra, DWLP_DLGPROC);
    if dlgproc == 0 {
        return default(ctx, handle, message, wparam, lparam);
    }
    let args = vec![Arg::Value(hwnd), Arg::Value(message), Arg::Value(wparam), Arg::Value(lparam)];
    Ok(Reply::Call(Callback { target: dlgproc, args, then: Then::DefDlg { hwnd: handle, message, wparam, lparam } }))
}

/// ダイアログの手続きの答えをそのまま返すメッセージ (WM_CTLCOLOR*・WM_COMPAREITEM・WM_VKEYTOITEM・WM_CHARTOITEM・WM_QUERYDRAGICON・WM_INITDIALOG)。
///
/// # 契約
/// - 後: その六種なら真 @kani(user_dialog_direct_results)
#[must_use]
pub const fn direct_result(message: u32) -> bool {
    matches!(message, 0x0132..=0x0138 | 0x0039 | 0x002E | 0x002F | 0x0037 | WM_INITDIALOG)
}

/// DefDlgProcA の続き: ダイアログの手続きの答え `result` を受ける。
///
/// # 契約
/// - 拒む: 既定の処理の拒むもの
/// - 後: 0 なら (ダイアログが残っていれば) 既定の処理、0 でなければ [`direct_result`] のメッセージと壊されたダイアログは答えを、他は DWLP_MSGRESULT を返す @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の処理の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32, u32) -> Result<Reply, End>)]
pub(crate) fn def_dlg_returned(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, result: u32) -> Result<Reply, End> {
    let Some(window) = ctx.dll().window(hwnd.0) else {
        return Ok(Reply::Return(result));
    };
    if result == 0 {
        return default(ctx, hwnd, message, wparam, lparam);
    }
    if direct_result(message) {
        return Ok(Reply::Return(result));
    }
    Ok(Reply::Return(extra_word(&window.extra, DWLP_MSGRESULT)))
}

/// ダイアログの既定の処理。
///
/// # 契約
/// - 拒む: 既定の押しボタンの無い DM_GETDEFID、UIS_INITIALIZE (0) でない WM_CHANGEUISTATE、DefWindowProcA の拒むものなら `End`
/// - 後: WM_SETFONT と WM_INITDIALOG は 0、WM_GETFONT はダイアログのフォント、DM_GETDEFID は既定の押しボタンの番号と DC_HASDEFID、
///   WM_CHANGEUISTATE (UIS_INITIALIZE、0) は何も送らず 0、WM_NCDESTROY はテンプレートの書体のフォントを消してから DefWindowProcA
///   (Windows 実機 guest/dialog.golden の font.after)。他は DefWindowProcA @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DefWindowProcA の失敗
fn default(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "DefDlgProcA";
    let modal = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?;
    match message {
        control::WM_SETFONT | WM_INITDIALOG => Ok(Reply::Return(0)),
        control::WM_GETFONT => Ok(Reply::Return(modal.font)),
        DM_GETDEFID => match modal.def_id {
            0 => Err(unsupported(API, User32Case::GetDefIdWithoutDefault)),
            id => Ok(Reply::Return(DC_HASDEFID << 16 | (id & 0xFFFF))),
        },
        WM_CHANGEUISTATE if wparam == UIS_INITIALIZE && lparam == 0 => Ok(Reply::Return(0)),
        WM_CHANGEUISTATE => Err(unsupported(API, User32Case::UnmeasuredUiState)),
        WM_NCDESTROY => {
            super::needs::delete_font(ctx, crate::win::gdi32::Hgdi(modal.font));
            super::defproc::def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam))
        }
        _ => super::defproc::def_window_proc_a(ctx, (hwnd.0, message, wparam, lparam)),
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 番号 `id` の子。無ければ ERROR_CONTROL_ID_NOT_FOUND、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_dlg_item(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (u32, u32)) -> Result<Reply, End> {
    match item(ctx, hwnd, id, 0)? {
        Ok(child) => Ok(Reply::Return(child.0)),
        Err(reply) => Ok(reply),
    }
}

/// 親 `hwnd` の番号 `id` の子。無ければ最後のエラーを書いて `value` を返す答え。
///
/// # 契約
/// - 後: 子。無い親は ERROR_INVALID_WINDOW_HANDLE、無い番号は ERROR_CONTROL_ID_NOT_FOUND で `value` を返す答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn item(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, id: u32, value: u32) -> Result<Result<Hwnd, Reply>, End> {
    if let Err(reply) = super::api::window_or_fail(ctx, hwnd, value)? {
        return Ok(Err(reply));
    }
    match child_by_id(ctx.dll(), Hwnd(hwnd), id) {
        Some(child) => Ok(Ok(child)),
        None => Ok(Err(ctx.fail(WinError::CONTROL_ID_NOT_FOUND, value)?)),
    }
}

/// # 契約
/// - 拒む: SetWindowTextA の拒むもの
/// - 後: 子があれば最後のエラーを 0 にして WM_SETTEXT を送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で FALSE @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_dlg_item_text_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, text): (u32, u32, u32)) -> Result<Reply, End> {
    match item(ctx, hwnd, id, FALSE)? {
        Ok(child) => {
            // 子があれば最後のエラーを 0 にする (Windows 実機 guest/dialog.golden の settext.error)。
            ctx.set_last_error(WinError::SUCCESS)?;
            super::msg::set_window_text_a(ctx, (child.0, text))
        }
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: GetWindowTextA の拒むもの
/// - 後: 子の GetWindowTextA の答え。無い子は入れ物の先頭を 0 にし (大きさが 0 でなければ)、ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物の先頭か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_dlg_item_text_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, buffer, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    match item(ctx, hwnd, id, 0)? {
        Ok(child) => super::wintext::get_window_text_a(ctx, (child.0, buffer, size)),
        Err(reply) => {
            if size != 0
                && let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &[0]).or_raise(at)?
            {
                return Ok(fault);
            }
            Ok(reply)
        }
    }
}

/// # 契約
/// - 拒む: SendMessageA の拒むもの
/// - 後: 子へメッセージを送った答え。無い子は ERROR_CONTROL_ID_NOT_FOUND で 0 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn send_dlg_item_message_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, message, wparam, lparam): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    match item(ctx, hwnd, id, 0)? {
        Ok(child) => super::msg::send_message_a(ctx, (child.0, message, wparam, lparam)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: ダイアログでないウィンドウなら `End`
/// - 後: RECT の四つを基準の単位で画素にして書き ([`to_pixels`] の左右と上下)、TRUE。読み書きできなければ access violation @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか RECT を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn map_dialog_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    if let Err(reply) = super::api::window_or_fail(ctx, hwnd, FALSE)? {
        return Ok(reply);
    }
    let units = modal(ctx.dll(), Hwnd(hwnd)).map(|modal| modal.units).ok_or(unsupported("MapDialogRect", User32Case::MapNonDialog))?;
    let bytes = match abi::read_value::<[u8; 16]>(ctx.core().process, ctx.env(), Va::new(rect)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let given = Rect::from_bytes(bytes);
    let [left, top, right, bottom] = to_pixels([given.left, given.top, given.right, given.bottom], units);
    let mapped = Rect { left, top, right, bottom };
    if let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &mapped.bytes()).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: なし
/// - 後: 系の書体の基準の単位 0x00100008 (縦 16、横 8。Windows 実機 guest/dialog.golden の base.units) @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
const fn get_dialog_base_units(_: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(SYSTEM_BASE_UNITS))
}
