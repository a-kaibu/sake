//! COMBOBOX の手続きを受け継いだ、項目の無い CBS_DROPDOWNLIST の欄 (体験版 c02c の TNewComboBox)。
//!
//! Windows 実機 (guest/wizrun.ja-golden) で測ったこと: 見えない親の中に作ると、縦の棒と縁の様式を自分で外し、開く一覧のウィンドウを番号 1000 の
//! 子として作って自分から親へ知らせ (できた一覧に親は無い)、書体の高さに 8 を足した高さになる。

use crate::seq::Words;
use sake_save::Save;
use sake::end::End;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::Reply;
use sake::win::api::{Dll, TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use crate::User;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::caption::{GWL_EXSTYLE, GWL_STYLE, Icons};
use super::super::child::{WM_PARENTNOTIFY, notify};
use super::super::control::{COMBO_EXTRA_HEIGHT, WM_SETFONT};
use super::super::control::combo::{CB_ERR, CB_GETCOUNT, CB_GETCURSEL, CB_SETCURSEL};
use super::super::defproc::{WM_SETTEXT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::super::family::WS_CHILD;
use super::super::{Border, Family, Hwnd, Life, Rect, Role, Window, needs};
use super::{COMBO_BOX_PROC, Creation, Derived, LIST_BOX_PROC};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_TABSTOP | CBS_HASSTRINGS | CBS_AUTOHSCROLL | CBS_DROPDOWNLIST)。
const MEASURED_STYLE: u32 = 0x4421_0243;
/// WS_VSCROLL。
const WS_VSCROLL: u32 = 0x0020_0000;
/// 測った作成の拡張の様式 (WS_EX_CLIENTEDGE)。
const MEASURED_EX_STYLE: u32 = 0x0000_0200;
/// 開く一覧の番号。
const LIST_ID: u32 = 1000;
/// CB_LIMITTEXT。
const CB_LIMITTEXT: u32 = 0x0141;
/// CB_GETDROPPEDSTATE。
const CB_GETDROPPEDSTATE: u32 = 0x0157;

/// 欄の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Choice {
    /// 開く一覧のウィンドウ (WM_CREATE の前は無い)。
    #[save(1)]
    list: Option<Hwnd>,
}

/// 作り方 `creation` の欄の始めの状態。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: 開く一覧の無い欄 @test(sake::wizard wizrun_matches_japanese_windows) @kani(user_choice_styles)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Creation) -> Option<Choice>)]
const fn created(creation: Creation) -> Option<Choice> {
    if creation.style == MEASURED_STYLE && creation.ex_style == MEASURED_EX_STYLE { Some(Choice { list: None }) } else { None }
}

/// 項目の無い欄の、状態に依らないメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: 中に入力欄が無いので WM_SETTEXT と CB_LIMITTEXT は CB_ERR、選びの無い CB_GETCURSEL と選びを解く CB_SETCURSEL も CB_ERR。様式の WM_STYLECHANGED は -1。CB_GETCOUNT・CB_GETDROPPEDSTATE・様式の WM_STYLECHANGING・WM_SIZE・WM_MOVE・WM_UAHDESTROYWINDOW・WM_DESTROY は 0 @kani(user_choice_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
const fn answer(message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (WM_SETTEXT, _, _) | (CB_LIMITTEXT, _, 0) | (CB_GETCURSEL, 0, 0) | (CB_SETCURSEL, CB_ERR, 0) => Some(CB_ERR),
        (WM_STYLECHANGED, GWL_STYLE | GWL_EXSTYLE, _) => Some(u32::MAX),
        (CB_GETCOUNT | CB_GETDROPPEDSTATE, 0, 0) | (WM_STYLECHANGING, GWL_STYLE | GWL_EXSTYLE, _) | (WM_SIZE | WM_MOVE | WM_UAHDESTROYWINDOW | WM_DESTROY, _, _) => Some(0),
        _ => None,
    }
}

/// 様式 (`index` は GWL_STYLE か GWL_EXSTYLE) を `old` から `new` へ替える知らせの二つの段と、その間で替える段。
///
/// # 契約
/// - 後: WM_STYLECHANGING・替える段・WM_STYLECHANGED @test(sake::wizard wizrun_matches_japanese_windows)
///
/// 篩型で絞らない: 様式はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, [u32; 2]) -> [Step; 3])]
pub(crate) const fn restyle(hwnd: Hwnd, index: u32, [old, new]: [u32; 2]) -> [Step; 3] {
    let effect = if index == GWL_EXSTYLE { Effect::ExStyle { hwnd, value: new } } else { Effect::Style { hwnd, value: new } };
    [send_style(hwnd, WM_STYLECHANGING, index, [old, new]), Step::Effect(effect), send_style(hwnd, WM_STYLECHANGED, index, [old, new])]
}

/// 様式の知らせ `message` の段。
///
/// # 契約
/// - 後: 前と後の様式を渡す段 @test(sake::wizard wizrun_matches_japanese_windows)
///
/// 篩型で絞らない: 様式はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, u32, [u32; 2]) -> Step)]
const fn send_style(hwnd: Hwnd, message: u32, index: u32, styles: [u32; 2]) -> Step {
    Step::Send(Send { hwnd, message, wparam: Param::Value(index), lparam: Param::Style(styles), check: Check::Nothing })
}

/// WM_NCCREATE: 作り方 `creation` の欄の状態を持たせ、縦の棒と縁の様式を外す。
///
/// # 契約
/// - 拒む: [`created`] の拒む様式か、題名が空でなければ `End`。題名を読めなければ access violation
/// - 後: 最後のエラーを 0 にし、様式の知らせを、同じ様式、WS_VSCROLL を外した様式、WS_EX_CLIENTEDGE を外した拡張の様式の順に送って TRUE @test(sake::wizard wizrun_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を持たせた後で列を始める途中で止まる
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Creation) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, creation: Creation) -> Result<Reply, End> {
    let text = match super::super::control::messages::control_text(ctx, COMBO_BOX_PROC, creation.title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let choice = created(creation).filter(|_| text.is_empty()).ok_or(unsupported(COMBO_BOX_PROC, User32Case::UnmeasuredDerivedCreation))?;
    super::adopt(ctx, hwnd, Derived::ComboBox(choice))?;
    let mut steps = vec![Step::Succeed];
    steps.extend(restyle(hwnd, GWL_STYLE, [MEASURED_STYLE; 2]));
    steps.extend(restyle(hwnd, GWL_STYLE, [MEASURED_STYLE, MEASURED_STYLE & !WS_VSCROLL]));
    steps.extend(restyle(hwnd, GWL_EXSTYLE, [MEASURED_EX_STYLE, 0]));
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 欄 `hwnd` の開く一覧のウィンドウを作る (隠れた、親の無いウィンドウ)。
///
/// # 契約
/// - 拒む: ウィンドウの番号が尽きれば `Limit`。欄が無いか、一覧の手続きの入口が尽きれば内部の不変条件の違反
/// - 後: 欄と同じスレッドの、一覧のウィンドウのハンドル @test(sake::wizard wizrun_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手続きの入口を作った後で番号が尽きる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Hwnd, End>)]
fn drop_list(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Hwnd, End> {
    let proc_addr = needs::api_gate(ctx, Dll::Sakeuser32, LIST_BOX_PROC)?;
    let (user, surfaces, _) = needs::surfaces(ctx);
    let list = user.take_hwnd().ok_or(End::Limit(kome::Resource::HostMemory))?;
    let combo = user.windows.get_mut(hwnd).ok_or(state("一覧を作る欄が無い"))?;
    let window = Window {
        atom: 0,
        thread: combo.thread,
        proc_addr,
        style: WS_CHILD,
        ex_style: 0,
        instance: combo.instance,
        window: Rect::default(),
        seat: super::super::seat::Seat::default(),
        text: sake::text::Wide::default(),
        user_data: 0,
        extra: Box::default(),
        life: Life::Alive,
        update: super::super::update::Update::default(),
        erase: false,
        unerased: false,
        size_pending: false,
        border: Border::Raw,
        icons: Icons::default(),
        ime_status_open: false,
        deactivations: 0,
        left: crate::Moves::default(),
        shutdown_reason: false,
        cues_hidden: combo.cues_hidden,
        props: Vec::new(),
        menu: None,
        scroll: None,
        system_menu: None,
        family: Family::Top,
        children: Vec::new(),
        role: Role::Derived(Box::new(Derived::DropList)),
    };
    combo.role = Role::Derived(Box::new(Derived::ComboBox(Choice { list: Some(list) })));
    user.open(surfaces, list, window);
    Ok(list)
}

/// 欄 `hwnd` を、書体 `font` (0 なら既定の SYSTEM_FONT) の文字の高さに合わせる段。
///
/// # 契約
/// - 拒む: gdi32 の測れない書体、収まらない高さは `End`。欄が無ければ内部の不変条件の違反
/// - 後: 高さが文字の高さに 8 を足したものの SetWindowPos と同じ段 @test(sake::wizard wizrun_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書体を測る DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Vec<Step>, End>)]
fn fit(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<Vec<Step>, End> {
    let (cell, _) = match font {
        0 => needs::stock_text(ctx, &[]).ok_or(state("標準の書体の高さ"))?,
        _ => super::widths(ctx, COMBO_BOX_PROC, font, &[])?,
    };
    let height = cell.checked_add(COMBO_EXTRA_HEIGHT).ok_or_else(|| unsupported(COMBO_BOX_PROC, User32Case::UnmeasuredDerivedMessage))?;
    super::super::child::shift::heighten(ctx, hwnd, height)
}

/// 欄 `hwnd` のメッセージ。
///
/// # 契約
/// - 拒む: 測っていないメッセージなら `End`
/// - 後: [`answer`] の答え。WM_CREATE は一覧を作って自分へ知らせ ([`drop_list`])、システムの書体の高さに合わせて ([`fit`]) 一覧のハンドル (0 でない値。Windows は走らせるたびに違う番地)、WM_PARENTNOTIFY は親へそのまま送って TRUE、WM_SETFONT は最後のエラーを 0 にし、書体の高さに合わせて TRUE、WM_WINDOWPOSCHANGING は TRUE、WM_NCDESTROY は一覧も壊し、最後のエラーを 0 にして TRUE、他の測ったメッセージは DefWindowProcA と同じ @test(sake::wizard wizrun_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Choice, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, choice: Choice, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if let Some(value) = answer(message, wparam, lparam) {
        return Ok(Reply::Return(value));
    }
    let thread = ctx.thread();
    match message {
        WM_CREATE => {
            let list = drop_list(ctx, hwnd)?;
            let mut steps = vec![Step::Send(Send::values(hwnd, Words { message: WM_PARENTNOTIFY, wparam: notify(WM_CREATE, LIST_ID), lparam: list.0 }))];
            steps.extend(fit(ctx, hwnd, 0)?);
            seq::run(ctx, thread, steps, Done::Value(list.0))
        }
        WM_PARENTNOTIFY => {
            let Some(Family::Child { parent, .. }) = ctx.dll().window(hwnd.0).map(|window| window.family) else {
                return Err(state("子でない欄"));
            };
            seq::run(ctx, thread, vec![Step::Send(Send::values(parent, Words { message: WM_PARENTNOTIFY, wparam, lparam }))], Done::Value(TRUE))
        }
        WM_SETFONT => {
            let mut steps = vec![Step::Succeed];
            steps.extend(fit(ctx, hwnd, wparam)?);
            seq::run(ctx, thread, steps, Done::Value(TRUE))
        }
        WM_WINDOWPOSCHANGING => Ok(Reply::Return(TRUE)),
        WM_NCDESTROY => {
            if let Some(window) = choice.list.and_then(|list| {
                let (user, surfaces, _) = needs::surfaces(ctx);
                user.forget(surfaces, list)
            }) {
                needs::release_props(ctx, &window.props);
            }
            ctx.fail(WinError::SUCCESS, TRUE)
        }
        WM_NCCALCSIZE | WM_WINDOWPOSCHANGED => def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ => Err(unsupported(COMBO_BOX_PROC, User32Case::UnmeasuredDerivedMessage)),
    }
}

#[cfg(kani)]
mod proofs;
