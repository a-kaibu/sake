//! 見えている一覧の描き方と、選択とフォーカス (日本語版 Windows 808 の guest/wizlist.ja-golden)。
//!
//! - 項目は親が WM_DRAWITEM で描く。DC はウィンドウの DC で、WM_SETFONT のフォントを選んである。
//! - 描き直しと選び直しは、初めに親へ WM_CTLCOLORLISTBOX を送り、答えのブラシと色は見ずに、背景を塗らない DC にしてから描かせる。フォーカスの印だけの描き直し
//!   (ODA_FOCUS) は、WM_CTLCOLORLISTBOX を送らず、背景を塗る初めの DC のまま描かせる。
//! - WM_PAINT は、フォーカスの印があれば外し、更新の領域にかかる項目を上から描かせ、印を戻す。印の DC はクライアントの全体、項目の DC は
//!   更新の領域だけに描く。
//! - LB_SETCURSEL は、前に選んだ項目を選んでいない状態で、新しい項目を選んだ状態で、別々の DC で描かせる。同じ項目でも二度描かせる。
//! - WM_SETFOCUS は選んだ項目に印を描かせて LBN_SETFOCUS を、WM_KILLFOCUS は印を外させて LBN_KILLFOCUS を親に知らせる。
//!   どちらもクライアントの全体の描き直しを、消去無しで求める。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::surface::Region;
use crate::User;
use sake::win::{Reply, state};
use super::super::super::seq::{self, Check, Effect, Param, Send, Step};
use super::super::super::{Family, Hwnd, needs};
use super::super::paint::Stage;
use super::super::view::command;
use super::note::{Note, items, step};
use super::{change, unmeasured};

/// WM_CTLCOLORLISTBOX。
const WM_CTLCOLORLISTBOX: u32 = 0x0134;
/// ODA_DRAWENTIRE。
const ENTIRE: u16 = 1;
/// ODA_SELECT。
const SELECT: u16 = 2;
/// ODA_FOCUS。
const FOCUS: u16 = 4;
/// ODS_SELECTED。
const SELECTED: u16 = 1;
/// ODS_FOCUS。
const FOCUSED: u16 = 0x10;
/// LBN_SETFOCUS。
const LBN_SETFOCUS: u32 = 4;
/// LBN_KILLFOCUS。
const LBN_KILLFOCUS: u32 = 5;

/// 一つの DC で親に描かせる組。
struct Pass {
    /// 描く領域。
    area: Region,
    /// 初めに WM_CTLCOLORLISTBOX を送るか。
    colored: bool,
    /// 項目の番号と、ODA_* と、ODS_*。
    draws: Vec<(u32, u16, u16)>,
}

/// 一覧 `hwnd` の組 `pass` の段。
///
/// # 契約
/// - 拒む: 子でない一覧は内部の不変条件の違反、DC を作れなければ `End`
/// - 後: フォントを選んだ DC で、色を尋ね (`colored` なら)、項目を描かせ、画面へ見せて DC を消す段 @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: フォントはどの値でも (選ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, Pass) -> Result<Vec<Step>, End>)]
fn steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32, pass: Pass) -> Result<Vec<Step>, End> {
    let Some(Family::Child { parent, .. }) = ctx.dll().window(hwnd.0).map(|window| window.family) else { return Err(state("子でない一覧")) };
    let dc = needs::window_dc(ctx, hwnd, Some(pass.area))?;
    needs::select_font(ctx, dc, font);
    let mut steps = Vec::with_capacity(pass.draws.len().saturating_add(2));
    if pass.colored {
        steps.push(Step::Send(Send { hwnd: parent, message: WM_CTLCOLORLISTBOX, wparam: Param::Value(dc.0), lparam: Param::Value(hwnd.0), check: Check::Colored { hwnd, dc } }));
    }
    for (item, action, state) in pass.draws {
        steps.push(step(ctx.dll(), Note::Draw { list: hwnd, item, action, state, dc })?);
    }
    steps.push(Step::Derived { hwnd, dc, stage: Stage::Shown });
    Ok(steps)
}

/// 見えている一覧 `hwnd` のクライアントの全体。
///
/// # 契約
/// - 拒む: 見えていない一覧 (描かずに何を変えるか測っていない) は `End`
/// - 後: 全体の領域 @test(sake::wizard wizlist_matches_japanese_windows)
fn whole(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Region, End> {
    if !super::super::super::family::shown(ctx.dll(), hwnd) {
        return Err(unmeasured());
    }
    Ok(Region::rect(seq::window_bounds(ctx, hwnd)?))
}

/// 項目 `wparam` を選ぶ (LB_SETCURSEL)。
///
/// # 契約
/// - 拒む: 無い番号 (-1 も)、フォーカスの印のある一覧、見えていない一覧なら `End`
/// - 後: 選んだ項目を替え、このファイルの頭の列を始めて番号を返す @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 選んだ項目を替えた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (無いものは断る)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn select(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32) -> Result<Reply, End> {
    let list = items(ctx.dll(), hwnd)?;
    let (font, selected) = (list.font, list.selected);
    if list.focused || list.entry(index).is_none() {
        return Err(unmeasured());
    }
    let area = whole(ctx, hwnd)?;
    let mut found = Vec::new();
    if let Some(old) = selected {
        found = steps(ctx, hwnd, font, Pass { area: area.clone(), colored: true, draws: vec![(old, SELECT, 0)] })?;
    }
    found.extend(steps(ctx, hwnd, font, Pass { area, colored: true, draws: vec![(index, SELECT, SELECTED)] })?);
    change(ctx.dll_mut(), hwnd, |items| items.selected = Some(index))?;
    seq::answering(ctx, found, index)
}

/// フォーカスを得た (`gained`) か失った。
///
/// # 契約
/// - 拒む: 選んだ項目の無い一覧、見えていない一覧なら `End`
/// - 後: クライアントの全体を (消去は求めずに) 更新の領域にし、印を描かせるか外させ、親に知らせる列を始めて 0 @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を替えた後で止まる
pub(super) fn focus(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, gained: bool) -> Result<Reply, End> {
    let list = items(ctx.dll(), hwnd)?;
    let font = list.font;
    let index = list.selected.ok_or_else(unmeasured)?;
    let area = whole(ctx, hwnd)?;
    let (flags, code) = if gained { (SELECTED | FOCUSED, LBN_SETFOCUS) } else { (SELECTED, LBN_KILLFOCUS) };
    let mut found = steps(ctx, hwnd, font, Pass { area: area.clone(), colored: false, draws: vec![(index, FOCUS, flags)] })?;
    found.push(command(ctx.dll(), hwnd, code)?);
    ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("一覧のウィンドウが無い"))?.update.replace(area);
    change(ctx.dll_mut(), hwnd, |items| items.focused = gained)?;
    seq::answering(ctx, found, 0)
}

/// 一覧 `hwnd` の WM_PAINT。
///
/// # 契約
/// - 拒む: 残った消去か、一つの長方形でない更新の領域なら `End`
/// - 後: このファイルの頭の列を始め、更新の領域を空にして 0 @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let whole = whole(ctx, hwnd)?;
    let window = ctx.dll().window(hwnd.0).ok_or(state("描く一覧が無い"))?;
    let update = Region::clone(&window.update);
    let [part] = update.areas() else { return Err(unmeasured()) };
    if window.erase {
        return Err(unmeasured());
    }
    let list = items(ctx.dll(), hwnd)?;
    let font = list.font;
    let mut draws = Vec::with_capacity(list.entries.len());
    let mut top = 0i64;
    for (index, entry) in (0u32..).zip(&list.entries) {
        let bottom = top.saturating_add(i64::from(entry.height));
        if part.top < bottom && top < part.bottom {
            draws.push((index, ENTIRE, if list.selected == Some(index) { SELECTED } else { 0 }));
        }
        top = bottom;
    }
    let mark = list.selected.filter(|_| list.focused);
    let marked = |flags| mark.map(|index| Pass { area: whole.clone(), colored: false, draws: vec![(index, FOCUS, flags)] });
    let mut found = Vec::new();
    for pass in [marked(SELECTED), Some(Pass { area: update.clone(), colored: true, draws }), marked(SELECTED | FOCUSED)].into_iter().flatten() {
        found.extend(steps(ctx, hwnd, font, pass)?);
    }
    found.push(Step::Effect(Effect::Validate(hwnd)));
    seq::answering(ctx, found, 0)
}
