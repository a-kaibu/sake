//! システムのクラスの手続きを受け継いだゲストのクラスのウィンドウ (Delphi の VCL の TRichEditViewer・TNewCheckListBox・TNewButton・
//! TNewStaticText)。
//!
//! VCL は GetClassInfoA で得た RICHEDIT・LISTBOX・BUTTON・STATIC のクラスの手続きだけを自分のものに替えて RegisterClassA で登録し、
//! 元の手続きを CallWindowProcA で呼ぶ。元の手続き ([`Base`] ごとの sake.dll の入口) は、初めに受ける WM_NCCREATE で、ウィンドウに
//! 自分の状態 ([`Derived`]) を持たせる。
//!
//! Windows 実機 (808、体験版 c02c と同じ形) で測ったこと: RICHEDIT は guest/richview.golden と guest/richja.ja-golden、
//! RichEdit20A は guest/rich20.golden と guest/rich20ja.ja-golden、LISTBOX・BUTTON・STATIC
//! (Common-Controls 6 の manifest のあるプロセス) は guest/stdctl.golden。
//!
//! どの種類も、見えない親の中の隠れた子だけを扱う。

pub mod class;
mod edges;
mod list;
mod rich;
pub mod stream;
mod uistate;
mod button;
mod label;

pub use self::class::Queries;
pub use self::rich::{Edition, RichText};
pub(super) use self::button::NFR_ANSI;
pub(super) use self::uistate::{UIS_INITIALIZE, WM_CHANGEUISTATE, WM_QUERYUISTATE, WM_UPDATEUISTATE, change as change_ui_state, query as query_ui_state, update as update_ui_state};

use crate::end::End;
use crate::guest::Va;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::{Family, Hwnd, Role};
use super::api::WM_NCCREATE;

/// RICHEDIT の手続きの、sake.dll の入口の名前。
pub(super) const RICH_EDIT_PROC: &str = "RichEditProc";
/// RichEdit20A の手続きの、sake.dll の入口の名前。
pub(super) const RICH_EDIT_20_PROC: &str = "RichEdit20AProc";
/// LISTBOX の手続きの、sake.dll の入口の名前。
pub(super) const LIST_BOX_PROC: &str = "ListBoxProc";
/// BUTTON の手続きの、sake.dll の入口の名前。
pub(super) const BUTTON_PROC: &str = "ButtonProc";
/// STATIC の手続きの、sake.dll の入口の名前。
pub(super) const STATIC_PROC: &str = "StaticProc";

/// CN_BASE + WM_PARENTNOTIFY (VCL が親に届いた知らせを子へ渡し直す番号。どの手続きも知らずに 0)。
const CN_PARENTNOTIFY: u32 = 0xBE10;

/// 受け継いだシステムのクラスの手続きの状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Derived {
    /// RICHEDIT。
    RichEdit(RichText),
    /// LISTBOX (項目の無いもの)。
    ListBox {
        /// WM_SETFONT のフォント。
        font: u32,
    },
    /// BUTTON (押しボタン)。
    Button {
        /// WM_SETFONT のフォント。
        font: u32,
        /// 既定の押しボタン (BS_DEFPUSHBUTTON) か。
        default: bool,
    },
    /// STATIC (文字)。
    Static {
        /// WM_SETFONT のフォント。
        font: u32,
    },
}

/// 受け継がれるシステムのクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Base {
    /// RICHEDIT か RichEdit20A。
    RichEdit(Edition),
    /// LISTBOX。
    ListBox,
    /// BUTTON。
    Button,
    /// STATIC。
    Static,
}

impl Base {
    /// 手続きの入口の名前。
    ///
    /// # 契約
    /// - 後: sake.dll の表の、その手続きの名前 @test(sake::guests stdctl::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Self) -> &str)]
    const fn proc_name(self) -> &'static str {
        match self {
            Base::RichEdit(Edition::One) => RICH_EDIT_PROC,
            Base::RichEdit(Edition::Two) => RICH_EDIT_20_PROC,
            Base::ListBox => LIST_BOX_PROC,
            Base::Button => BUTTON_PROC,
            Base::Static => STATIC_PROC,
        }
    }
}

/// 作る RICHEDIT・LISTBOX・BUTTON・STATIC の、CREATESTRUCTA から読んだ形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Creation {
    /// 様式。
    style: u32,
    /// 拡張の様式。
    ex_style: u32,
    /// 題名の番地 (NULL なら無い)。
    title: u32,
}

/// 元の手続き `base` が、メッセージ (`message`, `wparam`, `lparam`) を受けた。
///
/// # 契約
/// - 拒む: ゲストのクラスの子でないウィンドウ、WM_NCCREATE を受けていないゲストのウィンドウへの他のメッセージ、別の手続きを受け継いだウィンドウ、見えるウィンドウ、種類ごとの測っていない作り方とメッセージなら `End`
/// - 後: システムのコントロールなら [`super::control::control_proc`] と同じ。ゲストのクラスの子なら、WM_NCCREATE は状態を持たせて種類ごとの作る列を始め、他は種類ごとの答え @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 種類ごとの処理の途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Base, [u32; 4]) -> Result<Reply, End>)]
fn receive(ctx: &mut Ctx<'_, '_, User>, base: Base, [hwnd, message, wparam, lparam]: [u32; 4]) -> Result<Reply, End> {
    let api = base.proc_name();
    let handle = Hwnd(hwnd);
    let Some(window) = ctx.dll().window(hwnd) else {
        return Err(unsupported(api, User32Case::ControlProcOnOtherWindow));
    };
    let child = matches!(window.family, Family::Child { .. });
    let derived = match &window.role {
        Role::Control(_) => return super::control::control_proc(ctx, (hwnd, message, wparam, lparam)),
        Role::Guest if message == WM_NCCREATE && child => return create(ctx, base, handle, lparam),
        Role::Derived(derived) => derived.as_ref().clone(),
        Role::Guest | Role::Dialog(_) | Role::Screen => return Err(unsupported(api, User32Case::ControlProcOnOtherWindow)),
    };
    if super::family::shown(ctx.dll(), handle) {
        return Err(unsupported(api, User32Case::VisibleDerivedControl));
    }
    if message == CN_PARENTNOTIFY {
        return Ok(Reply::Return(0));
    }
    match (base, derived) {
        (Base::RichEdit(edition), Derived::RichEdit(rich)) if rich.edition() == edition => rich::message(ctx, handle, rich, [message, wparam, lparam]),
        (Base::ListBox, Derived::ListBox { font }) => list::message(ctx, handle, font, [message, wparam, lparam]),
        (Base::Button, Derived::Button { font, default }) => button::message(ctx, handle, (font, default), [message, wparam, lparam]),
        (Base::Static, Derived::Static { font }) => label::message(ctx, handle, font, [message, wparam, lparam]),
        (Base::RichEdit(_) | Base::ListBox | Base::Button | Base::Static, Derived::RichEdit(_) | Derived::ListBox { .. } | Derived::Button { .. } | Derived::Static { .. }) => {
            Err(unsupported(api, User32Case::ControlProcOnOtherWindow))
        }
    }
}

/// WM_NCCREATE を受けたゲストの子 `hwnd` に、手続き `base` の状態を持たせる。
///
/// # 契約
/// - 拒む: 見える親、種類ごとの測っていない作り方、LISTBOX・BUTTON・STATIC で Common-Controls 6 の manifest の無いプロセスなら `End`。CREATESTRUCTA か題名を読めなければ access violation
/// - 後: 状態を持たせ、LISTBOX・BUTTON・STATIC は題名を覚えて TRUE、RICHEDIT は [`rich::create`] の列を始める @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を持たせた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Base, Hwnd, u32) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, User>, base: Base, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let api = base.proc_name();
    let [_, _, _, _, _, _, _, _, style, title, _, ex_style] = match ctx.read_or_raise::<[u32; 12]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let creation = Creation { style, ex_style, title };
    let parent = match ctx.dll().window(hwnd.0).map(|window| window.family) {
        Some(Family::Child { parent, .. }) => parent,
        Some(Family::Top | Family::Owned { .. }) | None => return Err(state("子でないウィンドウの元の手続き")),
    };
    if super::family::shown(ctx.dll(), parent) {
        return Err(unsupported(api, User32Case::VisibleDerivedControl));
    }
    let themed = class::common_controls_6(ctx, api)?;
    let derived = match base {
        Base::RichEdit(edition) => return rich::create(ctx, hwnd, edition, creation),
        Base::ListBox | Base::Button | Base::Static if !themed => None,
        Base::ListBox => list::created(creation),
        Base::Button => button::created(creation),
        Base::Static => label::created(creation),
    };
    let derived = derived.ok_or(unsupported(api, User32Case::UnmeasuredDerivedCreation))?;
    adopt(ctx, hwnd, derived)?;
    // 題名は長さを切らずに覚える (guest/ctltwo.golden の label.length)。
    set_text(ctx, api, hwnd, title, None)
}

/// ウィンドウ `hwnd` に状態 `derived` を持たせる。
///
/// # 契約
/// - 拒む: 無いウィンドウは内部の不変条件の違反
/// - 後: 役が `Role::Derived` @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Derived) -> Result<(), End>)]
fn adopt(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, derived: Derived) -> Result<(), End> {
    ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("元の手続きのウィンドウが無い"))?.role = Role::Derived(Box::new(derived));
    Ok(())
}

/// WM_SETFONT で覚えるフォントを替えた状態にする。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウは内部の不変条件の違反
/// - 後: LISTBOX・BUTTON・STATIC の覚えたフォントが `font`。RICHEDIT は変えない (WM_GETFONT は 0 のまま) @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<(), End>)]
fn remember_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<(), End> {
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("元の手続きのウィンドウが無い"))?;
    let Role::Derived(derived) = &mut window.role else {
        return Err(state("元の手続きの状態が無い"));
    };
    match derived.as_mut() {
        Derived::ListBox { font: old } | Derived::Button { font: old, .. } | Derived::Static { font: old } => *old = font,
        Derived::RichEdit(_) => {}
    }
    Ok(())
}

/// WM_SETTEXT の文字を替える。
///
/// # 契約
/// - 拒む: 長すぎる文字なら `End`
/// - 後: ウィンドウの文字が `text` の文字列 (NULL なら空) になり、最後のエラーは変えず (`error` があればそれにして) TRUE。読めなければ access violation @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を替えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32, Option<WinError>) -> Result<Reply, End>)]
fn set_text(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, text: u32, error: Option<WinError>) -> Result<Reply, End> {
    let text = match super::control::messages::control_text(ctx, api, text)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("元の手続きのウィンドウが無い"))?.text = text;
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(crate::win::api::TRUE))
}

/// RICHEDIT の手続き (sake.dll の RichEditProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests richja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn rich_edit_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    receive(ctx, Base::RichEdit(Edition::One), [hwnd, message, wparam, lparam])
}

/// RichEdit20A の手続き (sake.dll の RichEdit20AProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests rich20::the_default_host_matches_windows) @test(sake::guests rich20ja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn rich_edit_20_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    receive(ctx, Base::RichEdit(Edition::Two), [hwnd, message, wparam, lparam])
}

/// LISTBOX の手続き (sake.dll の ListBoxProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn list_box_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    receive(ctx, Base::ListBox, [hwnd, message, wparam, lparam])
}

/// BUTTON の手続き (sake.dll の ButtonProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn button_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    receive(ctx, Base::Button, [hwnd, message, wparam, lparam])
}

/// STATIC の手続き (sake.dll の StaticProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn static_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    receive(ctx, Base::Static, [hwnd, message, wparam, lparam])
}
