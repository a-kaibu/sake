//! 見えるコントロールの描き直し: 親へ WM_CTLCOLOR* を送り、答えのブラシと DC の色で描く。
//!
//! Windows 実機 (guest/dxmenu.golden): 押しボタンは WM_CTLCOLORBTN、チェック ボックス・組の枠・文字の Static は
//! WM_CTLCOLORSTATIC、コンボボックスと中の Edit は WM_CTLCOLOREDIT を送る。使えない (WS_DISABLED) コンボボックスと Edit は
//! WM_CTLCOLORSTATIC。中の Edit は背景と文字の二度送る。使えなくした見える押しボタンは、すぐに二度描く (guest/sfxpress.golden)。ダイアログの既定の処理は色を DC に置き、COLOR_WINDOW か COLOR_3DFACE の
//! ブラシを返す。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::look::{Op, TextSize};
use crate::win::gdi32::surface::{Area, Region};
use crate::win::user32::User;
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::win::user32::syscolor::{Color, rgb};
use crate::win::user32::{Hwnd, Rect, Role, Window};
use crate::win::{Reply, state};

use super::button::Shown;
use super::look::{self, Label, Look, Paints};
use super::{Control, Kind, PBS_SMOOTH, SS_NOPREFIX, SS_TYPEMASK, STATIC_FLAGS};

/// WM_CTLCOLOREDIT。
pub(in crate::win::user32) const WM_CTLCOLOREDIT: u32 = 0x0133;
/// WM_CTLCOLORLISTBOX。
pub(in crate::win::user32) const WM_CTLCOLORLISTBOX: u32 = 0x0134;
/// WM_CTLCOLORBTN。
pub(in crate::win::user32) const WM_CTLCOLORBTN: u32 = 0x0135;
/// WM_CTLCOLORDLG。
pub(in crate::win::user32) const WM_CTLCOLORDLG: u32 = 0x0136;
/// WM_CTLCOLORSTATIC。
pub(in crate::win::user32) const WM_CTLCOLORSTATIC: u32 = 0x0138;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// 一つの WM_CTLCOLOR* の答えで描く部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// コントロールの全体。
    Whole,
    /// Edit の背景。
    Back,
    /// Edit の文字。
    Text,
    /// Edit の背景と文字 (選択を解いた描き直し)。
    Line,
}

/// WM_CTLCOLOR* の既定の処理の文字と背景の色 (背景の色のブラシを返す)。
///
/// # 契約
/// - 拒む: 測っていない番号は `None`
/// - 後: Edit と一覧は COLOR_WINDOW、ボタンとダイアログと Static は COLOR_3DFACE の背景で、文字は COLOR_WINDOWTEXT @test(sake::guests dxmenu::the_default_host_matches_windows) @kani(user_control_colors)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<(Color, Color)>)]
pub const fn colors(message: u32) -> Option<(Color, Color)> {
    match message {
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => Some((Color::WindowText, Color::Window)),
        WM_CTLCOLORBTN | WM_CTLCOLORDLG | WM_CTLCOLORSTATIC => Some((Color::WindowText, Color::Face3d)),
        _ => None,
    }
}

/// コントロール `hwnd` と、その状態。
///
/// # 契約
/// - 拒む: コントロールでなければ内部の不変条件の違反
/// - 後: ウィンドウとコントロールの状態
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn control(user: &User, hwnd: Hwnd) -> Result<(&Window, &Control), End> {
    let window = user.window(hwnd.0).ok_or(state("描くコントロールが無い"))?;
    match &window.role {
        Role::Control(control) => Ok((window, control)),
        Role::Guest | Role::Dialog(_) => Err(state("描くウィンドウがコントロールでない")),
    }
}

/// コントロール `window` の種類 `kind` の色の問いの番号と、問いごとに描く部分。
///
/// # 契約
/// - 拒む: 絵を測っていない種類・様式なら `UnmeasuredControlLook`
/// - 後: モジュールの説明の番号と部分 @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (分けるだけ)
#[flux_rs::spec(fn(&Window, &Kind) -> Result<(u32, &[Part]), User32Case>)]
const fn asks(window: &Window, kind: &Kind) -> Result<(u32, &'static [Part]), User32Case> {
    let field = if window.style & crate::win::user32::family::WS_DISABLED != 0 { WM_CTLCOLORSTATIC } else { WM_CTLCOLOREDIT };
    match kind {
        Kind::PushButton { .. } => Ok((WM_CTLCOLORBTN, &[Part::Whole])),
        Kind::CheckBox { .. } | Kind::GroupBox => Ok((WM_CTLCOLORSTATIC, &[Part::Whole])),
        Kind::TextStatic => {
            if window.style & (SS_TYPEMASK | STATIC_FLAGS) & !SS_NOPREFIX == 0 { Ok((WM_CTLCOLORSTATIC, &[Part::Whole])) } else { Err(User32Case::UnmeasuredControlLook) }
        }
        Kind::ComboBox { .. } => Ok((field, &[Part::Whole])),
        Kind::Edit { in_combo, multiline, .. } => {
            if *in_combo && !*multiline { Ok((field, &[Part::Back, Part::Text])) } else { Err(User32Case::UnmeasuredControlLook) }
        }
        Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } => Ok((WM_CTLCOLORSTATIC, &[Part::Whole])),
        Kind::Progress { .. } | Kind::RichEdit { .. } => Ok((WM_CTLCOLORSTATIC, &[])),
        Kind::FrameStatic => Err(User32Case::UnmeasuredControlLook),
    }
}

/// コントロール `hwnd` の部分 `part` の色を親へ問い、答えで描く段。
///
/// # 契約
/// - 拒む: 親が無ければ内部の不変条件の違反
/// - 後: 親への `message` (描く DC、コントロールのハンドル) @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32, Part) -> Result<Step, End>)]
fn ask(user: &User, hwnd: Hwnd, message: u32, part: Part) -> Result<Step, End> {
    let parent = user.parent_of(hwnd).ok_or(state("描くコントロールの親が無い"))?;
    Ok(Step::Send(Send { hwnd: parent, message, wparam: Param::Canvas(hwnd), lparam: Param::Value(hwnd.0), check: Check::Paint { control: hwnd, part } }))
}

/// 見える Edit `edit` を、選択を解いた後に描き直す段 (背景と文字を一度の問いで描く)。
///
/// # 契約
/// - 拒む: 親が無ければ内部の不変条件の違反
/// - 後: 親への WM_CTLCOLOREDIT 一つと、ホストへ見せる段 @test(sake::guests dlgstart::the_default_host_matches_windows)
pub(super) fn line_steps(user: &User, edit: Hwnd) -> Result<Vec<Step>, End> {
    let step = ask(user, edit, WM_CTLCOLOREDIT, Part::Line)?;
    Ok(vec![step, Step::Effect(Effect::Present(user.root_of(edit)))])
}

/// 親に色を問わずに描く部分: 縁 (刻んだ線・進み具合の棒・RICHEDIT) と、進み具合の棒と RICHEDIT の中 (壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: 滑らか (PBS_SMOOTH) でない棒なら `UnmeasuredControlLook`、DC を作れないか描けなければ `End`
/// - 後: 縁を親の DC に、棒の中を自分の DC に描いた @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 縁を描いた後で止まる
pub(in crate::win::user32) fn quiet(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(()) };
    let (rect, size, smooth) = (window.window, window.client.size(), window.style & PBS_SMOOTH != 0);
    let kind = control(ctx.dll(), hwnd)?.1.kind.clone();
    if matches!(kind, Kind::Progress { .. }) && !smooth {
        return Err(unsupported(API, User32Case::UnmeasuredControlLook));
    }
    let edges = if matches!(kind, Kind::RichEdit { .. }) { look::rich_frame } else { look::static_edge };
    let parent = ctx.dll().parent_of(hwnd).ok_or(state("描くコントロールの親が無い"))?;
    let origin = ctx.dll().window(parent.0).ok_or(state("コントロールの親が無い"))?.client;
    let seen = visible_region(ctx, parent)?;
    let dc = crate::win::user32::needs::control_dc(ctx, parent, seen, 0)?;
    crate::win::user32::needs::draw_look(ctx, dc, &edges(offset(rect, origin)))?;
    crate::win::user32::needs::discard_lent(ctx, dc);
    match kind {
        Kind::Progress { low, high, pos } => {
            let dc = canvas(ctx, hwnd)?;
            let room = size.0.saturating_sub(2);
            crate::win::user32::needs::draw_look(ctx, dc, &look::progress_ops(size, look::progress_length(room, low, high, pos)))?;
            crate::win::user32::needs::discard_lent(ctx, dc);
        }
        Kind::RichEdit { .. } => {
            crate::win::user32::richedit::text::paint(ctx, hwnd)?;
            super::caret::covered(ctx.dll_mut(), hwnd)?;
            super::caret::light(ctx, hwnd)?;
        }
        Kind::TextStatic | Kind::ImageStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } => {}
    }
    Ok(())
}

/// 画面の座標の矩形 `rect` の、クライアント `origin` の座標。
///
/// # 契約
/// - 後: 四辺から `origin` の左上を引いた矩形 @kani(user_look_offset)
pub(super) fn offset(rect: Rect, origin: Rect) -> Area {
    let from = |value: i32, start: i32| i64::from(value).saturating_sub(i64::from(start));
    Area { left: from(rect.left, origin.left), top: from(rect.top, origin.top), right: from(rect.right, origin.left), bottom: from(rect.bottom, origin.top) }
}

/// ウィンドウ `hwnd` の描ける範囲 (クライアントの座標): クライアントのうち全ての親のクライアントの中の所。
///
/// # 契約
/// - 拒む: ウィンドウか親が無ければ内部の不変条件の違反
/// - 後: 自分と全ての親のクライアントの重なり @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn visible_region(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Region, End> {
    let client = ctx.dll().window(hwnd.0).ok_or(state("描くウィンドウが無い"))?.client;
    let mut seen = Region::rect(seq::window_bounds(ctx, hwnd)?);
    let mut above = ctx.dll().parent_of(hwnd);
    while let Some(parent) = above {
        let rect = ctx.dll().window(parent.0).ok_or(state("コントロールの親が無い"))?.client;
        seen = seen.intersect_region(&Region::rect(offset(rect, client)));
        above = ctx.dll().parent_of(parent);
    }
    Ok(seen)
}

/// コントロール `hwnd` を描き直す段 (見えなければ無し)。
///
/// # 契約
/// - 拒む: コントロールでないか親が無ければ内部の不変条件の違反、[`asks`] の拒むものなら `End`
/// - 後: 見えれば、問いごとに親へ色を問うて描く段と、ホストへ見せる段 (更新の領域は残る) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn redraw_steps(user: &User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let (window, control) = control(user, hwnd)?;
    if !crate::win::user32::family::shown(user, hwnd) {
        return Ok(Vec::new());
    }
    let (message, parts) = asks(window, &control.kind).map_err(|case| unsupported(API, case))?;
    let mut steps: Vec<Step> = Vec::new();
    for part in parts {
        steps.push(ask(user, hwnd, message, *part)?);
    }
    if matches!(control.kind, Kind::EtchedStatic { .. } | Kind::Progress { .. } | Kind::RichEdit { .. }) {
        steps.push(Step::Quiet(hwnd));
    }
    steps.push(Step::Effect(Effect::Present(user.root_of(hwnd))));
    Ok(steps)
}

/// コントロールの WM_PAINT。
///
/// # 契約
/// - 拒む: [`steps`] の拒むもの
/// - 後: コントロールを描き直し、更新を済ませて 0 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(in crate::win::user32) fn paint_message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let mut steps = redraw_steps(ctx.dll(), hwnd)?;
    steps.push(Step::Effect(Effect::Validate(hwnd)));
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// フォーカスを得たボタンの WM_SETFOCUS: すぐに描く (求められていた WM_PAINT は残る)。
///
/// # 契約
/// - 拒む: [`steps`] の拒むもの
/// - 後: 見えれば描き直して 0 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn focus_gained(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let steps = redraw_steps(ctx.dll(), hwnd)?;
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// フォーカスを失ったボタンの WM_KILLFOCUS: すぐに描き、もう一度の WM_PAINT も求める。
///
/// # 契約
/// - 拒む: [`steps`] の拒むもの
/// - 後: 見えれば、描き直した後に更新の領域を作って 0 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn focus_lost(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let mut steps = redraw_steps(ctx.dll(), hwnd)?;
    if !steps.is_empty() {
        steps.push(Step::Effect(Effect::Invalidate(hwnd)));
    }
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// コントロールへ描く DC: 描ける範囲は、クライアントのうち全ての親のクライアントの中の所。
///
/// # 契約
/// - 拒む: コントロールが無ければ内部の不変条件の違反、DC を作れなければ `End`
/// - 後: コントロールのフォントを選んだ新しい DC (使い終えたら消す) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作る途中で止まる
pub(in crate::win::user32) fn canvas(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Hgdi, End> {
    let font = control(ctx.dll(), hwnd)?.1.font;
    let seen = visible_region(ctx, hwnd)?;
    crate::win::user32::needs::control_dc(ctx, hwnd, seen, font)
}

/// 描く文字と寸法。
///
/// # 契約
/// - 拒む: 幅 `room` に収まらないか行を替える文字なら `ControlTextWraps`、寸法を引けなければ `End`
/// - 後: `prefix` なら & を解いた文字と、その寸法と、下線の位置 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (写して測るだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi, &[u8], bool, i64) -> Result<Label, End>)]
fn label(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8], prefix: bool, room: i64) -> Result<Label, End> {
    let code_page = ctx.core().code_page;
    let found = if prefix { look::mnemonic(text, |byte| match code_page {
        crate::run::CodePage::Western => false,
        crate::run::CodePage::Japanese => crate::win::kernel32::codepage::cp932::is_lead(byte),
    }) } else { look::Mnemonic { text: text.to_vec(), marked: None } };
    let size: TextSize = crate::win::user32::needs::text_size(ctx, dc, &found.text)?;
    if size.width > room || found.text.iter().any(|byte| matches!(byte, b'\n' | b'\r' | b'\t')) {
        return Err(unsupported(API, User32Case::ControlTextWraps));
    }
    let underline = match found.marked {
        Some((from, to)) => {
            let before = found.text.get(..from).ok_or(state("下線の文字の位置"))?;
            let letter = found.text.get(from..to).ok_or(state("下線の文字の位置"))?;
            Some((crate::win::user32::needs::text_size(ctx, dc, before)?.width, crate::win::user32::needs::text_size(ctx, dc, letter)?.width))
        }
        None => None,
    };
    Ok(Label { text: found.text, size, underline })
}

/// コントロール `hwnd` の部分 `part` を、親の答えのブラシ `brush` と DC `dc` の色で描く (壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: 既定でない色かブラシ、収まらない文字、測っていない種類なら `End`
/// - 後: [`look::ops`] の絵を DC に描いた @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵の途中で止まる
pub(in crate::win::user32) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, part: Part, dc: Hgdi, brush: Hgdi) -> Result<(), End> {
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(());
    }
    let (window, control) = control(ctx.dll(), hwnd)?;
    let (message, _) = asks(window, &control.kind).map_err(|case| unsupported(API, case))?;
    let (text, back) = colors(message).ok_or(state("コントロールの色の問い"))?;
    let enabled = window.style & crate::win::user32::family::WS_DISABLED == 0;
    let focused = ctx.dll().queues.get(&window.thread).and_then(|queue| queue.focus) == Some(hwnd);
    let size = window.client.size();
    let (words, kind, font) = (window.text.clone(), control.kind.clone(), Hgdi(control.font));
    let prefix = window.style & SS_NOPREFIX == 0;
    if !crate::win::user32::needs::default_colors(ctx, dc, brush, text, back) {
        return Err(unsupported(API, User32Case::CustomControlColors));
    }
    let wide = i64::from(size.0);
    let blank = Label { text: Vec::new(), size: TextSize { width: 0, height: 0, ascent: 0 }, underline: None };
    let measured = match &kind {
        Kind::GroupBox | Kind::TextStatic => enabled,
        Kind::ComboBox { .. } => !focused,
        // 選択は、フォーカスのある、使える Edit の全体を選んだものだけを測った。
        Kind::Edit { selection, .. } => match selection.ends() {
            (0, 0) => enabled || !focused,
            (from, to) => enabled && focused && (from == to || (from == 0 && u32::try_from(words.len()) == Ok(to))),
        },
        Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::EtchedStatic { .. } => true,
        Kind::ImageStatic { image } => *image != 0,
        Kind::FrameStatic | Kind::Progress { .. } | Kind::RichEdit { .. } => false,
    };
    if !measured {
        return Err(unsupported(API, User32Case::UnmeasuredControlLook));
    }
    let (look, label) = match kind {
        Kind::PushButton { default, pressed } => (Look::Push { default, shown: Shown { checked: None, pressed, focused }, enabled }, label(ctx, dc, &words, true, wide)?),
        Kind::CheckBox { checked, pressed } => {
            let left = look::check_text(crate::win::user32::needs::text_size(ctx, dc, b"0")?.width);
            (Look::Check { shown: Shown { checked: Some(checked), pressed, focused }, enabled, left }, label(ctx, dc, &words, true, wide.saturating_sub(left))?)
        }
        Kind::GroupBox => (Look::Group, label(ctx, dc, &words, true, wide.saturating_sub(look::GROUP_TEXT))?),
        Kind::TextStatic => (Look::Text, label(ctx, dc, &words, prefix, wide)?),
        Kind::ComboBox { .. } => (Look::Combo { enabled, arrow: look::arrow_of(size.1).ok_or(unsupported(API, User32Case::UnmeasuredControlLook))? }, blank),
        Kind::EtchedStatic { .. } => (Look::Etched, blank),
        Kind::ImageStatic { image } => (Look::Image(Hgdi(image)), blank),
        Kind::Edit { selection, .. } => match part {
            Part::Whole | Part::Back => (Look::EditBack, blank),
            Part::Text | Part::Line => {
                let margin = crate::win::user32::needs::edit_margin(ctx, font).map_err(|error| unsupported(API, crate::win::user32::dialog::font_case(error)))?;
                let left = i64::from(margin);
                (Look::EditText { enabled, left, chosen: selection.ends().0 != selection.ends().1 }, label(ctx, dc, &words, false, wide.saturating_sub(left))?)
            }
        },
        Kind::FrameStatic | Kind::Progress { .. } | Kind::RichEdit { .. } => return Err(unsupported(API, User32Case::UnmeasuredControlLook)),
    };
    let paints = Paints { brush, text: rgb(text) };
    if part == Part::Line {
        crate::win::user32::needs::draw_look(ctx, dc, &look::ops(Look::EditBack, size, &label, paints))?;
    }
    crate::win::user32::needs::draw_look(ctx, dc, &look::ops(look, size, &label, paints))?;
    match part {
        // 背景を塗り直すとキャレットも消えている。
        Part::Back => super::caret::covered(ctx.dll_mut(), hwnd)?,
        Part::Text => super::caret::light(ctx, hwnd)?,
        Part::Whole | Part::Line => {}
    }
    Ok(())
}

/// ダイアログ `hwnd` のクライアントの全体を、DC `dc` にブラシ `brush` で塗る (壊れていれば何もしない)。
///
/// # 契約
/// - 拒む: ブラシでない答えなら `End`
/// - 後: DC の切り抜きの中の、クライアントの全体を塗った @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗る途中で止まる
pub(in crate::win::user32) fn fill(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, brush: Hgdi) -> Result<(), End> {
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(());
    }
    let whole = seq::window_bounds(ctx, hwnd)?;
    crate::win::user32::needs::draw_look(ctx, dc, &[Op::Brush(whole, brush)])
}
