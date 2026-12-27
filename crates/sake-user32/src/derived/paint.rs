//! 見えている BUTTON と STATIC の元の手続きの描き方 (Common-Controls 6)。
//!
//! 日本語版 Windows 実機 (808、guest/wizpaint.ja-golden):
//! - STATIC の WM_PAINT は、自分の DC (WM_SETFONT のフォントを選んである) で親へ WM_CTLCOLORSTATIC を送り、返ったブラシでクライアントを
//!   塗り、自分へ文字を尋ねて (WM_GETTEXTLENGTH と WM_GETTEXT を二度、入れ物が倍の WM_GETTEXT を一度)、折り返して左上から書く。
//!   最後のエラーは変えない。
//! - BUTTON の WM_PAINT は、最後のエラーを 0 にし、描きためるメモリ DC で、原点を親に合わせて親へ WM_ERASEBKGND と WM_PRINTCLIENT
//!   (PRF_CLIENT) を、原点を戻して WM_CTLCOLORBTN を送り、フォントを選んで NM_CUSTOMDRAW の CDDS_PREERASE と CDDS_PREPAINT を
//!   知らせ、自分へ文字を尋ねて (一度と、倍の一度) から、画面へ写す。フォーカスの点線と下線は、UI の状態が隠していれば描かない。
//! - 隠していなければ、フォーカスのあるボタンは縁から 3 だけ内に点線を、どのボタンも & の次の文字に下線を引き、NM_CUSTOMDRAW の状態に
//!   CDIS_SHOWKEYBOARDCUES を立てる (guest/wiznext.ja-golden)。
//! - 見えているボタンが、点線と下線を現す WM_UPDATEUISTATE を受けると、更新の領域を変えずに、その場でウィンドウの DC に描く: 親へ
//!   WM_CTLCOLORBTN を二度 (WM_SETFONT のフォントを選ぶ前と後) 送り、背景も面も描き直さずに、WM_PAINT と同じ知らせと文字の後、点線を
//!   排他的論理和で引く。だから前の絵に点線が残っていれば消える (guest/wizcues.ja-golden)。隠す WM_UPDATEUISTATE は何も描かない。
//! - 見えている STATIC の WM_SETTEXT は、更新の領域を変えずに、その場で全体を WM_PAINT と同じに描く (guest/wiznext.ja-golden)。
//! - 見えている BUTTON の WM_SETTEXT は、更新の領域を変えずに、その場で親へ WM_CTLCOLORBTN を送ってから全体を WM_PAINT と同じに描き、最後の
//!   エラーを 0 にする (guest/wizmemo.ja-golden)。
//! - フォーカスが移ると、どちらのボタンも消去を求めずに全体を描き直す。

use sake_geom::{Point, Size};
use sake_save::Save;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::text::Wide;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::{Area, Region, Rgb};
use sake::win::kernel32::codepage;
use crate::User;
use sake::win::{Reply, state};
use super::super::control::look::{FOCUS_INSET, Slack, middle, nested};
use super::super::defproc::{PRF_CLIENT, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_NOTIFY, WM_PRINTCLIENT};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::super::syscolor::{Color, rgb};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::{Family, Hwnd, Role, Window, needs};
use super::{Derived, button, face};

/// 止めたときの文の名前。
const API: &str = "システムのクラスの手続きの描画";
/// NM_CUSTOMDRAW。
const NM_CUSTOMDRAW: u32 = 0xFFFF_FFF4;
/// CDDS_PREERASE。
const PRE_ERASE: u32 = 3;
/// CDDS_PREPAINT。
const PRE_PAINT: u32 = 1;
/// CDIS_FOCUS。
const FOCUSED: u32 = 0x10;
/// CDIS_SHOWKEYBOARDCUES。
const CUES: u32 = 0x200;

/// 描く列の、メッセージの間の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// ボタンか入力欄の縁の DC の原点を、親に合わせる。
    #[save(1)]
    Behind,
    /// 原点を戻す。
    #[save(2)]
    Front,
    /// ボタンの DC に WM_SETFONT のフォントを選ぶ。
    #[save(3)]
    Font,
    /// ボタンの面を描く。
    #[save(4)]
    Face,
    /// ボタンの文字を描いて画面へ写し、DC を消す。
    #[save(5)]
    Show,
    /// 文字の DC を消して画面へ見せる。
    #[save(6)]
    Shown,
    /// 欄のウィンドウの DC に、並べた文書を描いて画面へ見せ、DC を消す ([`super::view::draw`])。
    #[save(7)]
    Document,
    /// 入力欄の縁を描いて画面へ見せ、描きためた DC を消す ([`super::ink::draw_edge`])。
    #[save(8)]
    Edge,
    /// 欄のウィンドウの DC に、入力欄の文字と選びを描いて画面へ見せ、DC を消す ([`super::ink::draw_line`])。
    #[save(9)]
    Line,
    /// ウィンドウの DC に、ボタンの文字をその場で描いて画面へ見せ、DC を消す。
    #[save(10)]
    Cued,
    /// 棒のウィンドウの DC に、棒を描いて画面へ見せ、DC を消す ([`super::progress::draw`])。
    #[save(11)]
    Bar,
    /// ウィンドウの DC に、タブを描いて画面へ見せ、DC を消す ([`crate::inherited::tab::repainted`])。
    #[save(12)]
    Tabs,
}

/// 描くウィンドウと、その BUTTON か STATIC の状態。
///
/// # 契約
/// - 拒む: 無いウィンドウは `None`
/// - 後: ウィンドウと状態。システムの手続きを受け継いでいなければ `None` @test(sake::wizard wizpaint_matches_japanese_windows)
fn painted(user: &User, hwnd: Hwnd) -> Option<(&Window, &Derived)> {
    let window = user.window(hwnd.0)?;
    match &window.role {
        Role::Derived(derived) => Some((window, derived.as_ref())),
        Role::Guest | Role::Control(_) | Role::Dialog(_) | Role::Screen => None,
    }
}

/// 自分へ文字の長さを尋ねる段。
///
/// # 契約
/// - 後: `length` でない答えなら止まる WM_GETTEXTLENGTH の段 @test(sake::wizard wizpaint_matches_japanese_windows) @test(sake::wizard wizrun_matches_japanese_windows)
///
/// 篩型で絞らない: 長さはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32) -> Step)]
const fn ask_length(hwnd: Hwnd, length: u32) -> Step {
    Step::Send(Send { hwnd, message: WM_GETTEXTLENGTH, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Equals(length) })
}

/// 自分へ文字を尋ねる段。`pairs` 度、バイトの長さと、長さ + 1 の入れ物の文字を尋ね、終わりに、UTF-16 の長さ + 1 の倍の入れ物で尋ねる。
///
/// # 契約
/// - 拒む: 空の文字 (尋ね方を測っていない) と、変換できない文字は `End`
/// - 後: 違う長さか文字を答えれば止まる段の並び @test(sake::wizard wizpaint_matches_japanese_windows) @test(sake::wizard wizja_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの長さでも (数えるだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, &Wide, usize) -> Result<Vec<Step>, End>)]
fn ask_text(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, text: &Wide, pairs: usize) -> Result<Vec<Step>, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let bytes = super::super::wintext::ansi(ctx, API, text)?;
    let length = u32::try_from(bytes.len()).ok().filter(|length| *length != 0).ok_or_else(refuse)?;
    let room = length.checked_add(1).ok_or_else(refuse)?;
    let wide_room = u32::try_from(text.units().len()).ok().and_then(|units| units.checked_add(1)?.checked_mul(2)).ok_or_else(refuse)?;
    let ask = |room: u32| Step::Send(Send { hwnd, message: WM_GETTEXT, wparam: Param::Value(room), lparam: Param::Text { hwnd, room }, check: Check::Equals(length) });
    let count = ask_length(hwnd, length);
    let mut steps = Vec::new();
    for _ in 0..pairs {
        steps.extend([count, ask(room)]);
    }
    steps.push(ask(wide_room));
    Ok(steps)
}

/// コントロール `hwnd` の WM_PAINT の始め: ウィンドウ全体の領域と、消去を求められていれば自分へ WM_ERASEBKGND を送る段。
///
/// # 契約
/// - 拒む: 全体でない更新の領域なら `End`
/// - 後: 領域と段 @test(sake::wizard wizrich_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<(Region, Vec<Step>), End>)]
pub(crate) fn begin(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(Region, Vec<Step>), End> {
    let whole = Region::rect(seq::window_bounds(ctx, hwnd)?);
    let window = ctx.dll().window(hwnd.0).ok_or(state("描くコントロールが無い"))?;
    if *window.update != whole {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let erase = Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) });
    Ok((whole, if window.erase { vec![erase] } else { Vec::new() }))
}

/// ボタン `hwnd` の WM_PAINT。
///
/// # 契約
/// - 拒む: 測っていない大きさ、[`begin`] と [`ask_text`] の拒むものなら `End`
/// - 後: 消去を求められていれば最後のエラーを変えずに自分へ WM_ERASEBKGND を送り (guest/wizrich.ja-golden)、このファイルの頭の順の列を始めて 0 @test(sake::wizard wizpaint_matches_japanese_windows) @test(sake::wizard wizrich_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn button(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let (_, mut steps) = begin(ctx, hwnd)?;
    steps.extend(face_steps(ctx, hwnd)?);
    steps.push(Step::Effect(Effect::Validate(hwnd)));
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 見えているボタン `hwnd` の文字が WM_SETTEXT で替わった。
///
/// # 契約
/// - 拒む: [`face_steps`] の拒むものなら `End`
/// - 後: 最後のエラーを 0 にし、ウィンドウの DC で親へ WM_CTLCOLORBTN を送ってから、全体を [`face_steps`] で描いて TRUE を返す列を始める。更新の領域は変えない @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn renamed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let whole = Region::rect(seq::window_bounds(ctx, hwnd)?);
    let Some(Family::Child { parent, .. }) = ctx.dll().window(hwnd.0).map(|window| window.family) else { return Err(state("子でないボタン")) };
    let drawn = face_steps(ctx, hwnd)?;
    let dc = needs::window_dc(ctx, hwnd, Some(whole))?;
    let color = Send { hwnd: parent, message: WM_CTLCOLORBTN, wparam: Param::Value(dc.0), lparam: Param::Value(hwnd.0), check: Check::Colored { hwnd, dc } };
    let mut steps = vec![Step::Succeed, Step::Send(color), Step::Derived { hwnd, dc, stage: Stage::Shown }];
    steps.extend(drawn);
    steps.push(Step::Succeed);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(sake::win::api::TRUE))
}

/// ボタン `hwnd` の全体を描きためて画面へ写す段。
///
/// # 契約
/// - 拒む: 測っていない大きさと、[`ask_text`] の拒むものなら `End`
/// - 後: このファイルの頭の順の段 @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
fn face_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("描くボタンが無い"))?;
    let Family::Child { parent, id } = window.family else { return Err(state("子でないボタン")) };
    let size = window.client().size();
    if !face::measured(size) {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let texts = ask_text(ctx, hwnd, &window.text, 1)?;
    let dc = needs::buffer(ctx, size)?;
    let stage = |stage| Step::Derived { hwnd, dc, stage };
    let to_parent = |message, lparam, check| Step::Send(Send { hwnd: parent, message, wparam: Param::Value(dc.0), lparam: Param::Value(lparam), check });
    let notify = |stage| draw_notice((parent, id), hwnd, dc, stage);
    let mut steps = vec![
        Step::Succeed,
        stage(Stage::Behind),
        to_parent(WM_ERASEBKGND, 0, Check::Nothing),
        to_parent(WM_PRINTCLIENT, PRF_CLIENT, Check::Nothing),
        stage(Stage::Front),
        to_parent(WM_CTLCOLORBTN, hwnd.0, Check::Colored { hwnd, dc }),
        stage(Stage::Font),
        notify(PRE_ERASE),
        stage(Stage::Face),
        notify(PRE_PAINT),
    ];
    steps.extend(texts);
    steps.push(stage(Stage::Show));
    Ok(steps)
}

/// 見えているボタン `hwnd` の点線と下線が現れた (WM_UPDATEUISTATE)。
///
/// # 契約
/// - 拒む: 測っていない大きさ、[`ask_text`] の拒むものなら `End`
/// - 後: 隠さない状態にし、このファイルの頭の順でその場で描き、最後のエラーを 0 にして 0 を返す列を始める。更新の領域は変えない @test(sake::wizard wizcues_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で止まる
pub(super) fn cued(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let whole = Region::rect(seq::window_bounds(ctx, hwnd)?);
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("描くボタンが無い"))?;
    window.cues_hidden = false;
    let Family::Child { parent, id } = window.family else { return Err(state("子でないボタン")) };
    if !face::measured(window.client().size()) {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let text = window.text.clone();
    let texts = ask_text(ctx, hwnd, &text, 1)?;
    let dc = needs::window_dc(ctx, hwnd, Some(whole))?;
    let stage = |stage| Step::Derived { hwnd, dc, stage };
    let color = Step::Send(Send { hwnd: parent, message: WM_CTLCOLORBTN, wparam: Param::Value(dc.0), lparam: Param::Value(hwnd.0), check: Check::Colored { hwnd, dc } });
    let mut steps = vec![color, stage(Stage::Font), color, draw_notice((parent, id), hwnd, dc, PRE_ERASE), draw_notice((parent, id), hwnd, dc, PRE_PAINT)];
    steps.extend(texts);
    steps.extend([stage(Stage::Cued), Step::Succeed]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 親 `parent` へ、番号 `id` のボタン `button` の、DC `dc` の段 `stage` の NM_CUSTOMDRAW を知らせる段。
///
/// # 契約
/// - 後: 0 でない答えなら止まる WM_NOTIFY の段 @test(sake::wizard wizpaint_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn((Hwnd, u32), Hwnd, Hgdi, u32) -> Step)]
const fn draw_notice((parent, id): (Hwnd, u32), button: Hwnd, dc: Hgdi, stage: u32) -> Step {
    Step::Send(Send { hwnd: parent, message: WM_NOTIFY, wparam: Param::Value(id), lparam: Param::CustomDraw { button, dc, stage }, check: Check::Equals(0) })
}

/// 文字 `hwnd` の WM_PAINT。
///
/// # 契約
/// - 拒む: [`ask_text`] の拒むもの、残った消去なら `End`
/// - 後: 更新の領域へ [`write_steps`] で描いて更新の領域を空にし、0 を返す列を始める @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn label(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("描く文字が無い"))?;
    if window.erase {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let update = Region::clone(&window.update);
    let mut steps = write_steps(ctx, hwnd, font, update)?;
    steps.push(Step::Effect(Effect::Validate(hwnd)));
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 見えている文字 `hwnd` の文字が WM_SETTEXT で替わった。
///
/// # 契約
/// - 拒む: [`ask_text`] の拒むものなら `End`
/// - 後: 全体を [`write_steps`] で描き、文字が空でなければ最後のエラーを 0 にして、TRUE を返す列を始める。更新の領域は変えない @test(sake::wizard wiznext_matches_japanese_windows) @test(sake::wizard wizrun_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn rewritten(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<Reply, End> {
    let whole = Region::rect(seq::window_bounds(ctx, hwnd)?);
    let mut steps = write_steps(ctx, hwnd, font, whole)?;
    if ctx.dll().window(hwnd.0).is_some_and(|window| !window.text.is_empty()) {
        steps.push(Step::Succeed);
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(sake::win::api::TRUE))
}

/// 文字 `hwnd` の領域 `area` を描く段。
///
/// # 契約
/// - 拒む: [`ask_text`] の拒むものなら `End`
/// - 後: このファイルの頭の順の段 @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: 領域はどの形でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, Region) -> Result<Vec<Step>, End>)]
fn write_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32, area: Region) -> Result<Vec<Step>, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("描く文字が無い"))?;
    let Family::Child { parent, .. } = window.family else { return Err(state("子でない文字")) };
    // 空の文字は長さを尋ねるだけで終える (Windows 実機 guest/wizrun.ja-golden)。
    let texts = if window.text.is_empty() { vec![ask_length(hwnd, 0)] } else { ask_text(ctx, hwnd, &window.text, 2)? };
    let dc = needs::window_dc(ctx, hwnd, Some(area))?;
    needs::select_font(ctx, dc, font);
    let mut steps = vec![Step::Send(Send { hwnd: parent, message: WM_CTLCOLORSTATIC, wparam: Param::Value(dc.0), lparam: Param::Value(hwnd.0), check: Check::Colored { hwnd, dc } })];
    steps.extend(texts);
    steps.push(Step::Derived { hwnd, dc, stage: Stage::Shown });
    Ok(steps)
}

/// フォーカスの移ったボタン `hwnd` の全体を、消去を求めずに更新の領域にする。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 見えていれば更新の領域がクライアントの全体で、消去の求めは変えない @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn focus_moved(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let whole = Region::rect(seq::window_bounds(ctx, hwnd)?);
    if super::super::family::shown(ctx.dll(), hwnd) {
        ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("フォーカスの移ったボタンが無い"))?.update.replace(whole);
    }
    Ok(())
}

/// NM_CUSTOMDRAW の NMCUSTOMDRAW の 48 バイト (項目の番号とその引数は 0)。
///
/// # 契約
/// - 拒む: 無いボタンは内部の不変条件の違反
/// - 後: 通知の頭・段 `stage`・DC・クライアントの全体・状態 ([`item_state`]) @test(sake::wizard wizpaint_matches_japanese_windows)
///
/// 篩型で絞らない: 段はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, Hgdi, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn custom_draw(user: &User, hwnd: Hwnd, dc: Hgdi, stage: u32) -> Result<Vec<u8>, End> {
    let window = user.window(hwnd.0).ok_or(state("描くボタンが無い"))?;
    let Family::Child { id, .. } = window.family else { return Err(state("子でないボタン")) };
    let (width, height) = window.client().size();
    let focused = user.queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
    Ok(sake::guest::le_bytes(&[hwnd.0, id, NM_CUSTOMDRAW, stage, dc.0, 0, 0, width, height, 0, item_state(focused, window.cues_hidden), 0]))
}

/// NM_CUSTOMDRAW の項目の状態。
///
/// # 契約
/// - 後: フォーカスがあれば CDIS_FOCUS、点線と下線を隠していなければ CDIS_SHOWKEYBOARDCUES @kani(user_themed_button_state)
///
/// 篩型で絞らない: 真偽を写すだけ
#[must_use]
#[flux_rs::spec(fn(bool, bool) -> u32)]
const fn item_state(focused: bool, hidden: bool) -> u32 {
    let cues = if hidden { 0 } else { CUES };
    if focused { cues | FOCUSED } else { cues }
}

/// 大きさ `room` の入れ物へ WM_GETTEXT が書き終えた中身 (文字と 0)。
///
/// # 契約
/// - 拒む: 既定の ANSI コードページにできない文字は `End`
/// - 後: ウィンドウの文字の後ろを 0 で埋めた `room` バイト。無いウィンドウは全て 0 @test(sake::wizard wizpaint_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさは [`ask_text`] が決めたもの
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn answered_text(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, room: u32) -> Result<Vec<u8>, End> {
    let mut bytes = match ctx.dll().window(hwnd.0) {
        Some(window) => super::super::wintext::ansi(ctx, API, &window.text)?,
        None => Vec::new(),
    };
    bytes.resize(sake::guest::host_len(room), 0);
    Ok(bytes)
}

/// WM_CTLCOLORBTN・WM_CTLCOLORSTATIC の答え `brush` を受けた。
///
/// # 契約
/// - 拒む: ボタンの COLOR_3DFACE の単色でないブラシか、黒でない文字の色。文字の DC の背景の色と違うブラシ。[`write`] の拒むもの
/// - 後: ボタンと入力欄 ([`super::ink::colored`]) は確かめるだけ。一覧は答えを見ずに、背景を塗らない DC にする。文字は面を塗り、折り返した行を書いた @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hgdi, u32) -> Result<(), End>)]
pub(crate) fn colored(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, brush: u32) -> Result<(), End> {
    let Some((window, derived)) = painted(ctx.dll(), hwnd) else { return Ok(()) };
    if matches!(derived, Derived::ListBox(_)) {
        needs::leave_background(ctx, dc);
        return Ok(());
    }
    let fill = needs::solid_brush(ctx, brush).ok_or(unsupported(API, User32Case::ControlColorBrush))?;
    let colors = needs::dc_colors(ctx, dc).ok_or(state("描く DC が無い"))?;
    let (text, back) = colors.0.plain().zip(colors.1.plain()).ok_or(unsupported(API, User32Case::ControlColorChanged))?;
    match derived {
        Derived::Button { .. } => {
            if fill != rgb(Color::Face3d) {
                return Err(unsupported(API, User32Case::ControlColorBrush));
            }
            if text != rgb(Color::ButtonText) {
                return Err(unsupported(API, User32Case::ControlColorChanged));
            }
            Ok(())
        }
        Derived::Static { .. } => {
            if back != fill {
                return Err(unsupported(API, User32Case::ControlColorChanged));
            }
            let (width, height) = window.client().size();
            write(ctx, hwnd, dc, (Hgdi(brush), text), (width, height))
        }
        // 複数行の欄は、VCL の読むだけの欄の COLOR_BTNFACE も測った (guest/wizmemo.ja-golden の face)。
        Derived::Edit(field) => super::ink::colored(if field.many() { back } else { rgb(Color::Window) }, fill, text),
        Derived::ListBox(_) | Derived::RichEdit(_) | Derived::ComboBox(_) | Derived::DropList | Derived::Progress(_) => Err(state("描く列の無いコントロール")),
    }
}

/// 文字 `hwnd` の面をブラシで塗り、行 (SS_LEFTNOWORDWRAP でなければ折り返す) を左上から色 `text` で書く。
///
/// # 契約
/// - 拒む: 変換できない文字、[`super::super::drawtext::wrapped_rows`] と [`needs::draw_look`] の拒むもの
/// - 後: 塗りと行を描いた @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (切り抜く)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hgdi, (Hgdi, Rgb), (u32, u32)) -> Result<(), End>)]
fn write(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, (brush, text): (Hgdi, Rgb), (width, height): (u32, u32)) -> Result<(), End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let code_page = ctx.core().code_page;
    let window = ctx.dll().window(hwnd.0).ok_or(state("描く文字が無い"))?;
    let units = window.text.units().to_vec();
    let limit = if super::label::wraps(window.style) { i32::try_from(width).map_err(|_| refuse())? } else { i32::MAX };
    let rows = super::super::drawtext::wrapped_rows(ctx, dc, &units, limit)?;
    let mut ops = vec![Op::Brush(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) }), brush)];
    for row in rows {
        if !row.text.is_empty() {
            ops.push(Op::Text((0, row.top), codepage::ansi(&row.text, code_page).ok_or_else(refuse)?, text, Smoothing::Font));
        }
    }
    needs::draw_look(ctx, dc, &ops)
}

/// ボタン `hwnd` の文字を面の真ん中に書き、隠していなければ、下線と、フォーカスがあれば点線も引く。
///
/// # 契約
/// - 拒む: [`super::super::control::paint::label`] と [`needs::draw_look`] の拒むもの
/// - 後: & を解いた文字を黒で、幅と高さの真ん中に書いた @test(sake::wizard wizpaint_matches_japanese_windows) @test(sake::wizard wiznext_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
fn caption(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi) -> Result<(), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("描くボタンが無い"))?;
    let (width, height) = window.client().size();
    let (width, height) = (i64::from(width), i64::from(height));
    let focused = ctx.dll().queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
    let words = super::super::wintext::ansi(ctx, API, &window.text)?;
    let mut label = super::super::control::paint::label(ctx, dc, &words, true, (width, height))?;
    let mut ops = Vec::new();
    if window.cues_hidden {
        label.underline = None;
    } else if focused {
        ops.push(Op::Dots(nested(Area::at(Point { x: 0, y: 0 }, Size { width, height }), FOCUS_INSET), rgb(Color::Face3d)));
    }
    let at = (middle(Slack { room: width, size: label.size.width }), middle(Slack { room: height, size: label.size.height }));
    super::super::control::look::write(&mut ops, &label, at, rgb(Color::ButtonText), Smoothing::Font);
    needs::draw_look(ctx, dc, &ops)
}

/// 描く列の段 `stage` をする。
///
/// # 契約
/// - 拒む: 親の描いた背景が COLOR_3DFACE の一色でないボタンの面 (隅の色が混ざる)、[`caption`] の拒むもの
/// - 後: [`Stage`] の通り。手続きが壊したウィンドウは、DC を消すだけ @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(crate) fn advance(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, stage: Stage) -> Result<(), End> {
    let found = painted(ctx.dll(), hwnd).map(|(window, derived)| (window.client(), (window.family, window.window), derived.clone()));
    match (stage, found) {
        (Stage::Behind, Some((_, (family, outer), derived))) => {
            if let Derived::Edit(field) = derived {
                super::ink::hollow(ctx, hwnd, field, dc)?;
            }
            let at = super::super::family::relative(ctx.dll(), family, outer).ok_or(state("描くコントロールの親が無い"))?;
            needs::move_origin(ctx, dc, Point { x: at.x.wrapping_neg(), y: at.y.wrapping_neg() });
        }
        (Stage::Front, Some(_)) => needs::move_origin(ctx, dc, Point { x: 0, y: 0 }),
        (Stage::Font, Some((_, _, Derived::Button { font }))) => needs::select_font(ctx, dc, font),
        (Stage::Face, Some((client, _, Derived::Button { .. }))) => {
            if !needs::plain(ctx, dc, rgb(Color::Face3d)) {
                return Err(unsupported(API, User32Case::UnmeasuredControlFace));
            }
            let default = ctx.dll().window(hwnd.0).is_some_and(|window| button::default(window.style));
            needs::draw_look(ctx, dc, &face::ops(default, client.size()))?;
        }
        (Stage::Show, found) => {
            if let Some((client, _, _)) = found {
                caption(ctx, hwnd, dc)?;
                let system = Region::rect(seq::window_bounds(ctx, hwnd)?);
                let screen = needs::window_dc(ctx, hwnd, Some(system))?;
                needs::show_buffer(ctx, screen, dc, client.size())?;
                needs::discard_dc(ctx, screen);
                present(ctx, hwnd);
            }
            needs::discard_buffer(ctx, dc);
        }
        (Stage::Cued, found) => {
            if found.is_some() {
                caption(ctx, hwnd, dc)?;
            }
            needs::discard_dc(ctx, dc);
            present(ctx, hwnd);
        }
        (Stage::Document, found) => {
            if let Some((_, _, Derived::RichEdit(rich))) = found {
                super::view::draw(ctx, hwnd, rich, dc)?;
            }
            needs::discard_dc(ctx, dc);
            present(ctx, hwnd);
        }
        (Stage::Edge, found) => {
            if let Some((_, _, Derived::Edit(field))) = found {
                super::ink::draw_edge(ctx, hwnd, field, dc)?;
                present(ctx, hwnd);
            }
            needs::discard_buffer(ctx, dc);
        }
        (Stage::Line, found) => {
            if let Some((_, _, Derived::Edit(field))) = found {
                super::ink::draw_line(ctx, hwnd, field, dc)?;
            }
            needs::discard_dc(ctx, dc);
            present(ctx, hwnd);
        }
        (Stage::Bar, found) => {
            if let Some((_, _, Derived::Progress(bar))) = found {
                super::progress::draw(ctx, hwnd, bar, dc)?;
            }
            needs::discard_dc(ctx, dc);
            present(ctx, hwnd);
        }
        (Stage::Tabs, _) => {
            crate::inherited::tab::repainted(ctx, hwnd, dc)?;
            needs::discard_dc(ctx, dc);
            present(ctx, hwnd);
        }
        (Stage::Shown, _) => {
            needs::discard_dc(ctx, dc);
            present(ctx, hwnd);
        }
        (Stage::Font | Stage::Face, Some((_, _, Derived::Static { .. } | Derived::Edit(_) | Derived::RichEdit(_) | Derived::ListBox(_) | Derived::ComboBox(_) | Derived::DropList | Derived::Progress(_)))) => return Err(state("ボタンでないウィンドウのボタンの段")),
        (Stage::Behind | Stage::Front | Stage::Font | Stage::Face, None) => {}
    }
    Ok(())
}

/// 描いた画素をホストへ見せる。
///
/// # 契約
/// - 後: [`sake_gdi32::windowed::WindowSurfaces::present`] と同じ @test(sake::wizard wizpaint_matches_japanese_windows)
/// - 変える: ctx
pub(super) fn present(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) {
    super::super::needs::present(ctx, hwnd);
}

#[cfg(kani)]
mod proofs;
