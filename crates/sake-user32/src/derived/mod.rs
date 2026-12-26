//! システムのクラスの手続きを受け継いだゲストのクラスのウィンドウ (Delphi の VCL の TRichEditViewer・TNewCheckListBox・TNewButton・
//! TNewStaticText・TEdit)。
//!
//! VCL は GetClassInfoA で得た RICHEDIT・LISTBOX・BUTTON・STATIC・EDIT のクラスの手続きだけを自分のものに替えて RegisterClassA で登録し、
//! 元の手続きを CallWindowProcA で呼ぶ。元の手続き ([`Base`] ごとの sakeuser32.dll の入口) は、初めに受ける WM_NCCREATE で、ウィンドウに
//! 自分の状態 ([`Derived`]) を持たせる。
//!
//! Windows 実機 (808、体験版 c02c と同じ形) で測ったこと: RICHEDIT は guest/richview.golden と guest/rtfja.ja-golden、
//! RichEdit20A は guest/rich20.golden と guest/rich20ja.ja-golden、LISTBOX・BUTTON・STATIC
//! (Common-Controls 6 の manifest のあるプロセス) は guest/stdctl.golden、EDIT は guest/wizedit.ja-golden。
//!
//! RichEdit 1.0 の RICHEDIT は、見えない親の中の隠れた子だけを扱う。他は、見えない親の中に作ったものが見えてからも描く:
//! BUTTON と STATIC は [`paint`] (guest/wizpaint.ja-golden)、RichEdit20A は [`view`] (guest/wizrich.ja-golden)、EDIT は [`ink`]。

pub mod class;
mod edges;
mod face;
mod field;
mod ink;
pub mod paint;
pub(super) mod bar;
mod document;
pub(super) mod list;
mod rich;
pub mod stream;
mod uistate;
mod view;
mod button;
mod choice;
mod label;
mod progress;

pub use self::choice::Choice;
pub(crate) use self::choice::restyle;
pub use self::class::Queries;
pub use self::list::Items;
pub use self::progress::Bar;
pub use self::rich::{Edition, RichText};
pub use self::field::Field;
pub(super) use self::field::asked;
pub(super) use self::uistate::{UIS_INITIALIZE, WM_CHANGEUISTATE, WM_QUERYUISTATE, WM_UPDATEUISTATE, change as change_ui_state, query as query_ui_state, update as update_ui_state};

use sake_geom::{Point, Size};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::surface::Area;
use crate::User;
use sake::win::{Reply, state};
use super::{Family, Hwnd, Role, needs};
use super::api::WM_NCCREATE;
use super::control::WM_SETFONT;
use super::defproc::WM_SETTEXT;

/// WS_EX_CLIENTEDGE (測った Inno の欄の拡張の様式)。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// RICHEDIT の手続きの、sakeuser32.dll の入口の名前。
pub(super) const RICH_EDIT_PROC: &str = "RichEditProc";
/// RichEdit20A の手続きの、sakeuser32.dll の入口の名前。
pub(super) const RICH_EDIT_20_PROC: &str = "RichEdit20AProc";
/// LISTBOX の手続きの、sakeuser32.dll の入口の名前。
pub(super) const LIST_BOX_PROC: &str = "ListBoxProc";
/// BUTTON の手続きの、sakeuser32.dll の入口の名前。
pub(super) const BUTTON_PROC: &str = "ButtonProc";
/// STATIC の手続きの、sakeuser32.dll の入口の名前。
pub(super) const STATIC_PROC: &str = "StaticProc";
/// EDIT の手続きの、sakeuser32.dll の入口の名前。
pub(super) const EDIT_PROC: &str = "EditProc";
/// COMBOBOX の手続きの、sakeuser32.dll の入口の名前。
pub(super) const COMBO_BOX_PROC: &str = "ComboBoxProc";
/// msctls_progress32 の手続きの、sakeuser32.dll の入口の名前。
pub(super) const PROGRESS_PROC: &str = "ProgressProc";

/// アプリの番号 (WM_APP から 0xBFFF) か。VCL の CM_* (0xB000 から) と、親に届いた知らせを子へ渡し直す CN_* (0xBC00 から) がこの中にあり、
/// どの手続きも知らずに 0 を返す (guest/stdctl.golden の 0xBE10、guest/wizja.ja-golden の app)。
///
/// # 契約
/// - 後: 0x8000 以上 0xBFFF 以下なら真 @kani(user_application_messages)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
const fn application(message: u32) -> bool {
    matches!(message, 0x8000..=0xBFFF)
}

/// 受け継いだシステムのクラスの手続きの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Derived {
    /// RICHEDIT。
    #[save(1)]
    RichEdit(#[save(1)] RichText),
    /// LISTBOX。
    #[save(2)]
    ListBox(#[save(1)] Items),
    /// BUTTON (押しボタン)。
    #[save(3)]
    Button {
        /// WM_SETFONT のフォント。
        #[save(1)]
        font: u32,
    },
    /// STATIC (文字)。
    #[save(4)]
    Static {
        /// WM_SETFONT のフォント。
        #[save(1)]
        font: u32,
    },
    /// EDIT (一行の入力欄)。
    #[save(5)]
    Edit(#[save(1)] Field),
    /// COMBOBOX (CBS_DROPDOWNLIST)。
    #[save(6)]
    ComboBox(#[save(1)] Choice),
    /// COMBOBOX の開く一覧。
    #[save(7)]
    DropList,
    /// msctls_progress32。
    #[save(8)]
    Progress(#[save(1)] Bar),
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
    /// EDIT。
    Edit,
    /// COMBOBOX。
    ComboBox,
    /// msctls_progress32。
    Progress,
}

impl Base {
    /// 手続きの入口の名前。
    ///
    /// # 契約
    /// - 後: sakeuser32.dll の表の、その手続きの名前 @test(sake::guests stdctl::the_default_host_matches_windows)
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
            Base::Edit => EDIT_PROC,
            Base::ComboBox => COMBO_BOX_PROC,
            Base::Progress => PROGRESS_PROC,
        }
    }
}

/// 作る RICHEDIT・LISTBOX・BUTTON・STATIC・EDIT の、CREATESTRUCTA から読んだ形。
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
        Role::Control(_) => return super::control::control_proc(ctx, (Hwnd(hwnd), MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        Role::Guest if message == WM_NCCREATE && child => return create(ctx, base, handle, lparam),
        Role::Derived(derived) => derived.as_ref(),
        Role::Guest | Role::Dialog(_) | Role::Screen => return Err(unsupported(api, User32Case::ControlProcOnOtherWindow)),
    };
    // 見えるものは、描き方を測ったものの、測った変え方のメッセージだけ (STATIC の WM_SETTEXT は guest/wiznext.ja-golden、BUTTON は guest/wizmemo.ja-golden)。
    if super::family::shown(ctx.dll(), handle) && (message == WM_SETFONT || (message == WM_SETTEXT && !matches!(base, Base::Static | Base::Button))) {
        return Err(unsupported(api, User32Case::VisibleDerivedControl));
    }
    if application(message) {
        return Ok(Reply::Return(0));
    }
    match (base, derived) {
        (Base::RichEdit(edition), &Derived::RichEdit(rich)) if rich.edition() == edition => rich::message(ctx, handle, rich, [message, wparam, lparam]),
        (Base::ListBox, Derived::ListBox(_)) => list::message(ctx, handle, [message, wparam, lparam]),
        (Base::Button, &Derived::Button { font }) => button::message(ctx, handle, font, [message, wparam, lparam]),
        (Base::Static, &Derived::Static { font }) => label::message(ctx, handle, font, [message, wparam, lparam]),
        (Base::Edit, &Derived::Edit(field)) => field::message(ctx, handle, field, [message, wparam, lparam]),
        (Base::ComboBox, &Derived::ComboBox(choice)) => choice::message(ctx, handle, choice, [message, wparam, lparam]),
        (Base::Progress, &Derived::Progress(bar)) => progress::message(ctx, handle, bar, [message, wparam, lparam]),
        (Base::RichEdit(_) | Base::ListBox | Base::Button | Base::Static | Base::Edit | Base::ComboBox | Base::Progress, Derived::RichEdit(_) | Derived::ListBox(_) | Derived::Button { .. } | Derived::Static { .. } | Derived::Edit(_) | Derived::ComboBox(_) | Derived::DropList | Derived::Progress(_)) => {
            Err(unsupported(api, User32Case::ControlProcOnOtherWindow))
        }
    }
}

/// WM_NCCREATE を受けたゲストの子 `hwnd` に、手続き `base` の状態を持たせる。
///
/// # 契約
/// - 拒む: BUTTON の他の見える親、種類ごとの測っていない作り方、LISTBOX・BUTTON・STATIC・EDIT で Common-Controls 6 の manifest の無いプロセスなら `End`。CREATESTRUCTA か題名を読めなければ access violation
/// - 後: 状態を持たせ、LISTBOX・BUTTON・STATIC・EDIT は題名を覚えて TRUE (EDIT は最後のエラーを 0 にする)、RICHEDIT は [`rich::create`] の列を始める @test(sake::guests stdctl::the_default_host_matches_windows) @test(sake::guests richview::the_default_host_matches_windows)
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
    // 見える親の中に作るのを測ったのは BUTTON だけ (Windows 実機 guest/wiznext.ja-golden)。
    if base != Base::Button && super::family::shown(ctx.dll(), parent) {
        return Err(unsupported(api, User32Case::VisibleDerivedControl));
    }
    let themed = class::common_controls_6(ctx, api)?;
    let derived = match base {
        Base::RichEdit(edition) => return rich::create(ctx, hwnd, edition, creation),
        Base::ListBox | Base::Button | Base::Static | Base::Edit | Base::ComboBox | Base::Progress if !themed => None,
        Base::Progress => return progress::create(ctx, hwnd, creation),
        Base::ComboBox => return choice::create(ctx, hwnd, creation),
        Base::ListBox => list::created(creation),
        Base::Button => button::created(creation),
        Base::Static => label::created(creation),
        Base::Edit => field::created(creation),
    };
    let derived = derived.ok_or(unsupported(api, User32Case::UnmeasuredDerivedCreation))?;
    adopt(ctx, hwnd, derived)?;
    // 題名は長さを切らずに覚える (guest/ctltwo.golden の label.length)。
    set_text(ctx, api, hwnd, title, (base == Base::Edit).then_some(WinError::SUCCESS))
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
    ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("元の手続きのウィンドウが無い"))?.role = Role::Derived(Box::new(derived));
    Ok(())
}

/// WM_SETFONT で覚えるフォントを替えた状態にする。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウと、自分で替える EDIT ([`field`]) と LISTBOX ([`list`]) と棒 ([`progress`]) は内部の不変条件の違反
/// - 後: BUTTON・STATIC の覚えたフォントが `font`。RICHEDIT は並べる書体だけが替わる (WM_GETFONT は 0 のまま) @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<(), End>)]
fn remember_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<(), End> {
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("元の手続きのウィンドウが無い"))?;
    let Role::Derived(derived) = &mut window.role else {
        return Err(state("元の手続きの状態が無い"));
    };
    match derived.as_mut() {
        Derived::Button { font: old } | Derived::Static { font: old } => *old = font,
        Derived::RichEdit(rich) => rich.dress(font),
        Derived::Edit(_) | Derived::ListBox(_) | Derived::ComboBox(_) | Derived::DropList | Derived::Progress(_) => return Err(state("書体の他も替わるコントロール")),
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
    let text = super::wintext::title(ctx, &text)?;
    ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("元の手続きのウィンドウが無い"))?.text = text;
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(sake::win::api::TRUE))
}

/// RICHEDIT の手続き (sakeuser32.dll の RichEditProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests richview::the_default_host_matches_windows) @test(sake::wizard rtfja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn rich_edit_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    receive(ctx, Base::RichEdit(Edition::One), [hwnd.0, message.0, wparam.0, lparam.0])
}

/// RichEdit20A の手続き (sakeuser32.dll の RichEdit20AProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests rich20::the_default_host_matches_windows) @test(sake::wizard rich20ja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn rich_edit_20_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    receive(ctx, Base::RichEdit(Edition::Two), [hwnd.0, message.0, wparam.0, lparam.0])
}

/// LISTBOX の手続き (sakeuser32.dll の ListBoxProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn list_box_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    receive(ctx, Base::ListBox, [hwnd.0, message.0, wparam.0, lparam.0])
}

/// BUTTON の手続き (sakeuser32.dll の ButtonProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn button_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    receive(ctx, Base::Button, [hwnd.0, message.0, wparam.0, lparam.0])
}

/// STATIC の手続き (sakeuser32.dll の StaticProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn static_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    receive(ctx, Base::Static, [hwnd.0, message.0, wparam.0, lparam.0])
}

/// EDIT の手続き (sakeuser32.dll の EditProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn edit_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    receive(ctx, Base::Edit, [hwnd.0, message.0, wparam.0, lparam.0])
}

/// COMBOBOX の手続き (sakeuser32.dll の ComboBoxProc)。
///
/// # 契約
/// - 拒む: [`receive`] か [`super::inherited::combo::combo_proc`] の拒むもの
/// - 後: ダイアログのものか、Common-Controls 6 の manifest のあるプロセスでゲストのクラスの子として作るか作ったものは [`receive`]、他は [`super::inherited::combo::combo_proc`] の答え @test(sake::wizard wizrun_matches_japanese_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 選んだ処理の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn combo_box_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let newer = match ctx.dll().window(hwnd.0).map(|window| &window.role) {
        Some(Role::Control(_) | Role::Derived(_)) => true,
        Some(Role::Guest) => {
            let edged = ctx.dll().window(hwnd.0).is_some_and(|window| window.ex_style == WS_EX_CLIENTEDGE);
            message.0 == WM_NCCREATE && edged && class::common_controls_6(ctx, COMBO_BOX_PROC)?
        }
        Some(Role::Dialog(_) | Role::Screen) | None => false,
    };
    if newer {
        receive(ctx, Base::ComboBox, [hwnd.0, message.0, wparam.0, lparam.0])
    } else {
        super::inherited::combo::combo_proc(ctx, (hwnd, message, wparam, lparam))
    }
}

/// msctls_progress32 の手続き (sakeuser32.dll の ProgressProc)。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::wizard wizprog_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn progress_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    receive(ctx, Base::Progress, [hwnd.0, message.0, wparam.0, lparam.0])
}

/// 子 `hwnd` の、枠まで入れた長方形。親の面の座標。
///
/// # 契約
/// - 拒む: 無いウィンドウと、親の無いものは内部の不変条件の違反
/// - 後: 大きさがウィンドウの長方形と同じ @test(sake::wizard wizrich_matches_japanese_windows) @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Area, End>)]
fn outline(user: &User, hwnd: Hwnd) -> Result<Area, End> {
    let window = user.window(hwnd.0).ok_or(state("枠を描くコントロールが無い"))?;
    let at = super::family::relative(user, window.family, window.window).ok_or(state("枠を描くコントロールの親が無い"))?;
    let (width, height) = window.window.size();
    Ok(Area::at(Point { x: i64::from(at.x), y: i64::from(at.y) }, Size { width: i64::from(width), height: i64::from(height) }))
}

/// 書体 `font` の文字の升の高さと、文字 `letters` ごとの幅。
///
/// # 契約
/// - 拒む: gdi32 の測れない書体か文字なら `End`
/// - 後: 高さと、文字と同じ数の幅 (0x20 より小さい制御の文字は 0) @test(sake::wizard wizlines_matches_japanese_windows) @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &[u16]) -> Result<(i32, Vec<i32>), End>)]
fn widths(ctx: &mut Ctx<'_, '_, User>, api: &'static str, font: u32, letters: &[u16]) -> Result<(i32, Vec<i32>), End> {
    let dc = needs::buffer(ctx, (1, 1))?;
    needs::select_font(ctx, dc, font);
    let (cell, _) = needs::text_cell(ctx, api, dc.0)?;
    let mut widths = Vec::with_capacity(letters.len());
    for letter in letters {
        widths.push(if *letter < 0x20 { 0 } else { needs::text_letter(ctx, api, dc.0, *letter)? });
    }
    needs::discard_buffer(ctx, dc);
    Ok((cell, widths))
}

#[cfg(kani)]
mod proofs;
