//! EDIT の手続きを受け継いだ入力欄の絵とフォーカス。
//!
//! 日本語版 Windows 実機 (808、guest/wizedit.ja-golden、Common-Controls 6):
//! - WM_NCPAINT は、描きためる DC で親へ WM_CTLCOLOREDIT を送ってから、縁の絵ごとに、原点を親に合わせて WM_ERASEBKGND と WM_PRINTCLIENT
//!   (PRF_CLIENT) を、原点を戻して WM_CTLCOLORSTATIC を送り、1 を返す。フォーカスが移った後は、前の色と後の色の二枚を重ねる。
//! - WM_PAINT は、フォーカスが移っていれば自分へ WM_NCPAINT (1) を、消去を求められていれば WM_ERASEBKGND を送り、WM_CTLCOLOREDIT を送って
//!   文字を描く。フォーカスの無い欄をスレッドに挿入点が無いときに描くと、始めと WM_CTLCOLOREDIT の前に最後のエラーが ERROR_ACCESS_DENIED になる。
//! - 全てを選ぶ EM_SETSEL は、文字の右の端が書式の長方形を越えていれば、右の端が合うまで文字を左へ送り、WM_CTLCOLOREDIT を送って描き直す
//!   (guest/wizlong.ja-golden)。
//! - WM_SETFOCUS は、選びの終わりの文字の右端に挿入点を置き、書式の長方形だけの DC で WM_CTLCOLOREDIT を送って選びをその場で描き、EN_SETFOCUS を
//!   送り、消去を求めて縁も描き直させる。WM_KILLFOCUS は EN_KILLFOCUS を送り、消去を求めずに縁も描き直させ、選びは隠れるだけで残る。
//! - 複数行の欄 ([`super::field::memo`]、guest/wizmemo.ja-golden) は、WM_CTLCOLOREDIT の代わりに WM_CTLCOLORSTATIC を送り、縁の絵は一枚だけで、
//!   親の二つの消息と WM_CTLCOLORSTATIC の DC は、縁の内側 (棒も) を切り取りから抜く。WM_PAINT は、クライアントの縁の 1 の内側だけの DC で WM_CTLCOLORSTATIC を二度送る。最後のエラーは、縁を描き終えた後 0 のまま。
//!   選んだ文字の無い欄は、フォーカスの出入りで描き直さない。
//! - 選びは、フォーカスのある間だけ COLOR_HIGHLIGHT の上の COLOR_HIGHLIGHTTEXT で描く。COLOR_HIGHLIGHT は文字の右端の 1 右まで。

use crate::seq::Words;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::{Area, Region, Rgb};
use sake::win::kernel32::codepage;
use crate::User;
use sake::win::{Reply, state};
use super::super::defproc::{PRF_CLIENT, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_NCPAINT, WM_PRINTCLIENT};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::super::syscolor::{Color, rgb};
use super::super::{Family, Hwnd, Point, family, needs};
use super::{Derived, EDIT_PROC as API};
use super::field::{self, Field, Line, memo};
use super::paint::Stage;
use super::view::{EN_KILLFOCUS, EN_SETFOCUS, command};

/// 縁の太さ。
const EDGE: i64 = 2;
/// 5 列 (左の 2 列・間・右の 2 列) の色 (0xRRGGBB)。
type Colors = [u32; 5];
/// 縁の、5 行 (上の 2 行・間・下の 2 行) の色。
type Rows = [Colors; 5];
/// 地が COLOR_WINDOW の、フォーカスの無い縁。
const QUIET: Rows = [
    [0xF9_F9F9, 0xEE_EEEE, 0xEC_ECEC, 0xE8_E8E8, 0xF2_F2F2],
    [0xEE_EEEE, 0xFA_FAFA, 0xFE_FEFE, 0xF3_F3F3, 0xE7_E7E7],
    [0xEC_ECEC, 0xFE_FEFE, 0xFF_FFFF, 0xF7_F7F7, 0xE6_E6E6],
    [0xED_EDED, 0xDD_DDDD, 0xFE_FEFE, 0xDD_DDDD, 0xE8_E8E8],
    [0xF8_F8F8, 0x92_9292, 0x83_8383, 0x92_9292, 0xF8_F8F8],
];
/// 地が COLOR_WINDOW の、フォーカスのある縁。
const LIT: Rows = [
    [0xF9_F9F9, 0xEE_EEEE, 0xEC_ECEC, 0xEE_EEEE, 0xE9_F0F5],
    [0xED_EDED, 0xFB_FBFB, 0xFF_FFFF, 0xFB_FBFB, 0xDF_E5EB],
    [0xEC_ECEC, 0xFF_FFFF, 0xFF_FFFF, 0xFF_FFFF, 0xDD_E4E9],
    [0x00_67C0; 5],
    [0x28_7EC9, 0x00_67C0, 0x00_67C0, 0x00_67C0, 0x28_7EC9],
];
/// 地が COLOR_3DFACE の、フォーカスの無い縁 (guest/wizmemo.ja-golden の face.left)。
const FACE_QUIET: Rows = [
    [0xEF_EFEF, 0xEC_ECEC, 0xEC_ECEC, 0xE6_E6E6, 0xE8_E8E8],
    [0xED_EDED, 0xFA_FAFA, 0xFE_FEFE, 0xF3_F3F3, 0xE6_E6E6],
    [0xEC_ECEC, 0xFE_FEFE, 0xFF_FFFF, 0xF7_F7F7, 0xE6_E6E6],
    [0xEC_ECEC, 0xDD_DDDD, 0xFE_FEFE, 0xDD_DDDD, 0xE7_E7E7],
    [0xEE_EEEE, 0x92_9292, 0x83_8383, 0x92_9292, 0xEE_EEEE],
];
/// 地が COLOR_3DFACE の、フォーカスのある縁 (guest/wizmemo.ja-golden の face.focus)。
const FACE_LIT: Rows = [
    [0xEF_EFEF, 0xED_EDED, 0xEC_ECEC, 0xED_EDED, 0xDF_E6EB],
    [0xEC_ECEC, 0xFB_FBFB, 0xFF_FFFF, 0xFB_FBFB, 0xDE_E4EA],
    [0xEC_ECEC, 0xFF_FFFF, 0xFF_FFFF, 0xFF_FFFF, 0xDD_E4E9],
    [0x00_67C0; 5],
    [0x26_7CC7, 0x00_67C0, 0x00_67C0, 0x00_67C0, 0x26_7CC7],
];

/// 測っていない欄を断る。
///
/// # 契約
/// - 後: UnmeasuredField @test(sake::wizard wizedit_matches_japanese_windows)
fn unmeasured() -> End {
    unsupported(API, User32Case::UnmeasuredField)
}

/// 色 `word` (0xRRGGBB)。
///
/// # 契約
/// - 後: 上から赤・緑・青 @kani(user_field_edge_color)
///
/// 篩型で絞らない: 語はどの値でも (上のバイトは見ない)
#[must_use]
#[flux_rs::spec(fn(u32) -> Rgb)]
const fn color(word: u32) -> Rgb {
    let [_, red, green, blue] = word.to_be_bytes();
    Rgb { red, green, blue }
}

/// 地の色 `ground` (親が WM_CTLCOLORSTATIC に答えた色) に重ねた縁の色 (`lit` はフォーカスがあるか)。
///
/// # 契約
/// - 拒む: COLOR_WINDOW と COLOR_3DFACE の他の地なら `End`
/// - 後: 測った色の表 @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: 色はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Rgb, bool) -> Result<Rows, End>)]
fn shades(ground: Rgb, lit: bool) -> Result<Rows, End> {
    if ground == rgb(Color::Window) {
        Ok(if lit { LIT } else { QUIET })
    } else if ground == rgb(Color::Face3d) {
        Ok(if lit { FACE_LIT } else { FACE_QUIET })
    } else {
        Err(unsupported(API, User32Case::ControlColorBrush))
    }
}

/// ウィンドウの矩形 `whole` の、色 `shades` の縁の絵。
///
/// # 契約
/// - 後: 太さ 2 の縁の、角の 4 画素ずつと四辺の塗り @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(Area, Rows) -> Vec<Op>)]
fn edge(whole: Area, shades: Rows) -> Vec<Op> {
    let cuts = |from: i64, to: i64| [from, from.saturating_add(1), from.saturating_add(EDGE), to.saturating_sub(EDGE), to.saturating_sub(1), to];
    let (across, down) = (cuts(whole.left, whole.right), cuts(whole.top, whole.bottom));
    let mut ops = Vec::with_capacity(24);
    for (row, (colors, rows)) in shades.into_iter().zip(down.array_windows::<2>()).enumerate() {
        for (column, (word, columns)) in colors.into_iter().zip(across.array_windows::<2>()).enumerate() {
            // 真ん中はクライアント。
            if (row, column) != (2, 2) {
                ops.push(Op::Fill(Area { left: columns[0], top: rows[0], right: columns[1], bottom: rows[1] }, color(word)));
            }
        }
    }
    ops
}

/// 欄 `hwnd` の親へ、DC `dc` の色の問い `message` を送る段。
///
/// # 契約
/// - 拒む: 子でないウィンドウは内部の不変条件の違反
/// - 後: 答えを [`colored`] で確かめる段 @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, Hgdi, u32) -> Result<(Hwnd, Step), End>)]
pub(super) fn ask(user: &User, hwnd: Hwnd, dc: Hgdi, message: u32) -> Result<(Hwnd, Step), End> {
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else { return Err(state("子でない入力欄")) };
    Ok((parent, Step::Send(Send { hwnd: parent, message, wparam: Param::Value(dc.0), lparam: Param::Value(hwnd.0), check: Check::Colored { hwnd, dc } })))
}

/// 欄 `field` の、文字の地の色の問い。
///
/// # 契約
/// - 後: 一行の欄は WM_CTLCOLOREDIT、測った複数行の欄 (ES_READONLY) は WM_CTLCOLORSTATIC @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
#[flux_rs::spec(fn(Field) -> u32)]
const fn question(field: Field) -> u32 {
    if field.many() { WM_CTLCOLORSTATIC } else { WM_CTLCOLOREDIT }
}

/// 欄 `hwnd` のウィンドウの長方形の、親のクライアントからはみ出さない部分の大きさ。
///
/// # 契約
/// - 拒む: 親の左か上へはみ出すか、全てはみ出す欄 (Windows で測っていない) なら `End`
/// - 後: 右と下を親のクライアントまでに切った幅と高さ @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<(u32, u32), End>)]
fn shown_size(user: &User, hwnd: Hwnd) -> Result<(u32, u32), End> {
    let whole = super::outline(user, hwnd)?;
    let Some(Family::Child { parent, .. }) = user.window(hwnd.0).map(|window| window.family) else { return Err(state("子でない入力欄")) };
    let (width, height) = user.window(parent.0).ok_or(state("入力欄の親が無い"))?.client().size();
    let side = |from: i64, to: i64, room: u32| u32::try_from(to.min(i64::from(room)).saturating_sub(from)).ok().filter(|side| *side != 0 && from >= 0);
    side(whole.left, whole.right, width).zip(side(whole.top, whole.bottom, height)).ok_or_else(unmeasured)
}

/// 欄 `hwnd` の WM_NCPAINT。
///
/// # 契約
/// - 拒む: [`ask`] の拒むもの、DC を作れなければ `End`
/// - 後: このファイルの頭の順の列を始めて 1。縁は今のフォーカスの色になる @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn frame(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Reply, End> {
    let size = shown_size(ctx.dll(), hwnd)?;
    let dc = needs::buffer(ctx, size)?;
    let stage = |stage| Step::Derived { hwnd, dc, stage };
    let (parent, asked) = ask(ctx.dll(), hwnd, dc, question(field))?;
    let (_, behind) = ask(ctx.dll(), hwnd, dc, WM_CTLCOLORSTATIC)?;
    let to_parent = |message, lparam| Step::Send(Send { hwnd: parent, message, wparam: Param::Value(dc.0), lparam: Param::Value(lparam), check: Check::Nothing });
    let (drawn, pictures) = field.light();
    let mut steps = vec![asked, Step::Succeed];
    for _ in 0..pictures {
        steps.extend([stage(Stage::Behind), to_parent(WM_ERASEBKGND, 0), to_parent(WM_PRINTCLIENT, PRF_CLIENT), stage(Stage::Front), behind]);
    }
    steps.push(stage(Stage::Edge));
    super::adopt(ctx, hwnd, Derived::Edit(drawn))?;
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 欄 `hwnd` の WM_PAINT。
///
/// # 契約
/// - 拒む: [`super::paint::begin`]・[`ask`] の拒むものなら `End`
/// - 後: このファイルの頭の順の列を始めて 1 @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Reply, End> {
    let thread = ctx.thread();
    let caret = ctx.dll().carets.get(&thread).is_some_and(|caret| caret.owner.is_some());
    let denied = field.denied(caret);
    let (whole, erase) = super::paint::begin(ctx, hwnd)?;
    let area = if field.many() { Region::rect(memo::inside(ctx.dll(), hwnd)?) } else { whole };
    let dc = needs::window_dc(ctx, hwnd, Some(area))?;
    let (_, asked) = ask(ctx.dll(), hwnd, dc, question(field))?;
    let mut steps = Vec::new();
    if denied {
        steps.push(Step::Error(WinError::ACCESS_DENIED));
    }
    if field.stale() {
        steps.push(Step::Send(Send::values(hwnd, Words { message: WM_NCPAINT, wparam: 1, lparam: 0 })));
    }
    steps.extend(erase);
    steps.push(if denied { Step::Error(WinError::ACCESS_DENIED) } else { Step::Succeed });
    if field.many() {
        steps.push(asked);
    }
    steps.extend([asked, Step::Derived { hwnd, dc, stage: Stage::Line }, Step::Effect(Effect::Validate(hwnd))]);
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 欄 `hwnd` の領域 `area` だけを、色を問い合わせてその場で描き直す段。
///
/// # 契約
/// - 拒む: DC を作れないか、[`ask`] の拒むものなら `End`
/// - 後: 上の段 @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field, Area) -> Result<[Step; 2], End>)]
fn redraw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, area: Area) -> Result<[Step; 2], End> {
    let line = Region::rect(area);
    let dc = needs::window_dc(ctx, hwnd, Some(line))?;
    let (_, asked) = ask(ctx.dll(), hwnd, dc, question(field))?;
    Ok([asked, Step::Derived { hwnd, dc, stage: Stage::Line }])
}

/// 書式の長方形 (左・上・右・下) の領域。
///
/// # 契約
/// - 後: 同じ端の領域 @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (広げるだけ)
#[must_use]
#[flux_rs::spec(fn([i32; 4]) -> Area)]
pub(super) fn area([left, top, right, bottom]: [i32; 4]) -> Area {
    Area { left: i64::from(left), top: i64::from(top), right: i64::from(right), bottom: i64::from(bottom) }
}

/// 欄 `hwnd` の、全てを選ぶ EM_SETSEL。`field` は選んだ後の状態。
///
/// # 契約
/// - 拒む: [`field::line`] と [`field::scrolled`] の拒む文字、見えない欄で送る文字なら `End`
/// - 後: 文字の右の端が書式の長方形に入るように文字を送る。送る量が替われば [`redraw`] の列を始め、替わらなければ何も送らない。1 @test(sake::wizard wizlong_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で列を始める途中で止まる
pub(super) fn slide(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Reply, End> {
    let line = field::line(ctx, hwnd, field)?;
    let (sent, _) = line.left_of(line.letters.len()).and_then(|end| field::scrolled(end, line.room[2])).ok_or_else(unmeasured)?;
    super::adopt(ctx, hwnd, Derived::Edit(field.send(sent)))?;
    if sent == field.sent() {
        return Ok(Reply::Return(TRUE));
    }
    if !family::shown(ctx.dll(), hwnd) {
        return Err(unmeasured());
    }
    let mut steps = vec![Step::Succeed];
    steps.extend(redraw(ctx, hwnd, field, area(line.room))?);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 欄 `hwnd` の WM_SETFOCUS。
///
/// # 契約
/// - 拒む: 見えない欄、既にフォーカスのある欄、[`caret`] と [`memo::caret`] の拒むものなら `End`
/// - 後: このファイルの頭の順の列を始めて 1 @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 挿入点を置いた後で止まる
pub(super) fn gain(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Reply, End> {
    if field.active() || !family::shown(ctx.dll(), hwnd) {
        return Err(unmeasured());
    }
    let (at, room) = if field.many() { (memo::caret(ctx, hwnd, field)?, memo::inside(ctx.dll(), hwnd)?) } else { caret(ctx, hwnd, field)? };
    let thread = ctx.thread();
    ctx.dll_mut().carets.entry(thread).or_default().show(hwnd, at);
    super::adopt(ctx, hwnd, Derived::Edit(field.focus(true)))?;
    super::paint::focus_moved(ctx, hwnd)?;
    ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("フォーカスを得た入力欄が無い"))?.erase = true;
    let mut steps = vec![Step::Succeed];
    if field.marks() {
        steps.extend(redraw(ctx, hwnd, field, room)?);
    }
    steps.push(command(ctx.dll(), hwnd, EN_SETFOCUS)?);
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 全てを選んだ一行の欄 `hwnd` の、挿入点の位置と、書式の長方形。
///
/// # 契約
/// - 拒む: 全てを選んでいないか文字の無い欄、[`field::scrolled`] の拒む文字か、選んだときに [`slide`] で送っていない文字なら `End`
/// - 後: 選びの終わりの文字の右端と、書式の長方形 @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
fn caret(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<(Point, Area), End> {
    let line = field::line(ctx, hwnd, field)?;
    let count = usize::from(field.selected());
    if count == 0 || count != line.letters.len() {
        return Err(unmeasured());
    }
    let [_, top, right, _] = line.room;
    let (_, end) = line.left_of(count).and_then(|end| field::scrolled(end, right)).filter(|(sent, _)| *sent == field.sent()).ok_or_else(unmeasured)?;
    Ok((Point { x: end, y: top }, area(line.room)))
}

/// 欄 `hwnd` の WM_KILLFOCUS。
///
/// # 契約
/// - 拒む: フォーカスの無い欄なら `End`
/// - 後: 挿入点を消し (もう無ければ最後のエラーは ERROR_ACCESS_DENIED)、複数行の欄は、選んだ文字があれば選びを隠して描き直してから、EN_KILLFOCUS を送り、最後のエラーを 0 にして 1 を返す列を始める。全体と縁を描き直させる @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 挿入点を消した後で止まる
pub(super) fn lose(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Reply, End> {
    if !field.active() {
        return Err(unmeasured());
    }
    let thread = ctx.thread();
    let caret = ctx.dll_mut().carets.entry(thread).or_default();
    let owned = caret.owner == Some(hwnd);
    caret.forget(hwnd);
    let quiet = field.focus(false);
    super::adopt(ctx, hwnd, Derived::Edit(quiet))?;
    super::paint::focus_moved(ctx, hwnd)?;
    let mut steps = if owned { Vec::new() } else { vec![Step::Error(WinError::ACCESS_DENIED)] };
    if quiet.many() && quiet.marks() {
        let inside = memo::inside(ctx.dll(), hwnd)?;
        steps.extend(redraw(ctx, hwnd, quiet, inside)?);
        if owned {
            steps.push(Step::Succeed);
        }
    }
    steps.extend([command(ctx.dll(), hwnd, EN_KILLFOCUS)?, Step::Succeed]);
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 欄の色の問いの答え: 地の色 `fill` と DC の文字の色 `text`。`want` は測った地の色 (一行の欄は COLOR_WINDOW、複数行の欄は DC の背景の色)。
///
/// # 契約
/// - 拒む: `want` の単色でないブラシか、COLOR_WINDOWTEXT でない文字の色なら `End`
/// - 後: 何も描かない @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: 色はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Rgb, Rgb, Rgb) -> Result<(), End>)]
pub(super) fn colored(want: Rgb, fill: Rgb, text: Rgb) -> Result<(), End> {
    if fill != want {
        return Err(unsupported(API, User32Case::ControlColorBrush));
    }
    if text != rgb(Color::WindowText) {
        return Err(unsupported(API, User32Case::ControlColorChanged));
    }
    Ok(())
}

/// 複数行の欄 `hwnd` の縁の下の親の絵を、縁だけに描かせる。`dc` は [`frame`] の描きためる DC。
///
/// # 契約
/// - 拒む: [`shown_size`] の拒むものなら `End`
/// - 後: 複数行の欄なら、DC の切り取りから縁の内側を抜いた。一行の欄なら何も変えない @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn hollow(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, dc: Hgdi) -> Result<(), End> {
    if !field.many() {
        return Ok(());
    }
    let whole = super::outline(ctx.dll(), hwnd)?;
    let far = |from: i64, to: i64| to.saturating_sub(from).saturating_sub(EDGE);
    let hole = Area { left: EDGE, top: EDGE, right: far(whole.left, whole.right), bottom: far(whole.top, whole.bottom) };
    let size = shown_size(ctx.dll(), hwnd)?;
    needs::hollow(ctx, dc, size, hole);
    Ok(())
}

/// DC `dc` の背景の色。
///
/// # 契約
/// - 拒む: 無い DC は内部の不変条件の違反
/// - 後: 親が色の問いに答えるときに決めた背景の色 @test(sake::wizard wizmemo_matches_japanese_windows)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi) -> Result<Rgb, End>)]
pub(super) fn background(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Result<Rgb, End> {
    needs::dc_colors(ctx, dc).and_then(|(_, back)| back.plain()).ok_or(state("描く DC が無い"))
}

/// 欄 `hwnd` の縁を描く。`buffer` は [`frame`] の描きためる DC で、複数行の欄の地の色を持つ。
///
/// # 契約
/// - 拒む: [`shades`]・[`needs::frame_dc`] と [`needs::draw_look`] の拒むものなら `End`
/// - 後: 親の面の、クライアントの外に [`edge`] と、複数行の欄なら [`memo::bars`] を描いた @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(super) fn draw_edge(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, buffer: Hgdi) -> Result<(), End> {
    let whole = super::outline(ctx.dll(), hwnd)?;
    let ground = if field.many() { background(ctx, buffer)? } else { rgb(Color::Window) };
    let mut ops = edge(whole, shades(ground, field.active())?);
    if field.many() {
        ops.extend(memo::bars(ctx.dll(), hwnd, whole)?);
    }
    let dc = needs::frame_dc(ctx, hwnd, whole)?;
    needs::draw_look(ctx, dc, &ops)?;
    needs::discard_dc(ctx, dc);
    Ok(())
}

/// 欄 `hwnd` の文字と選びを DC `dc` に描く。
///
/// # 契約
/// - 拒む: [`field::line`] の拒むもの、升の高さが [`field::CELL`] でない書体、一部だけの選びなら `End`
/// - 後: 地を塗り、文字を描いた。フォーカスがあって選んでいれば、文字の後ろは COLOR_HIGHLIGHT。送った分だけ左から、書式の長方形の中だけに描く @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(super) fn draw_line(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, dc: Hgdi) -> Result<(), End> {
    if field.many() {
        return memo::draw(ctx, hwnd, field, dc);
    }
    let line = field::line(ctx, hwnd, field)?;
    let Line { ref letters, room: [left, top, _, bottom], cell, .. } = line;
    let from = i64::from(left).saturating_sub(i64::from(field.sent()));
    let end = i64::from(line.left_of(letters.len()).ok_or_else(unmeasured)?).saturating_sub(i64::from(field.sent()));
    let marked = field.active() && field.selected() != 0;
    if cell != field::CELL || (marked && usize::from(field.selected()) != letters.len()) {
        return Err(unmeasured());
    }
    needs::select_font(ctx, dc, field.font());
    let text = codepage::ansi(letters, ctx.core().code_page).ok_or_else(unmeasured)?;
    let room = area(line.room);
    let mut ops = vec![Op::Fill(seq::window_bounds(ctx, hwnd)?, rgb(Color::Window)), Op::Within(room)];
    if marked {
        ops.push(Op::Fill(Area { left: i64::from(left), top: i64::from(top), right: end.saturating_add(1), bottom: i64::from(bottom) }, rgb(Color::Highlight)));
    }
    if !text.is_empty() {
        ops.push(Op::Text((from, i64::from(top)), text, rgb(if marked { Color::HighlightText } else { Color::WindowText }), Smoothing::Font));
    }
    needs::draw_look(ctx, dc, &ops)
}

#[cfg(kani)]
mod proofs;
