//! 見える一覧の項目の行を枡ごとに描く段。持たない文字は親に LVN_GETDISPINFO で問う (Windows 実機 guest/listshow.golden)。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage;
use sake_gdi32::Hgdi;
use sake_user32_core::listview::act::Act;
use sake_geom::Size;
use sake_user32_core::listview::cut;
use sake_user32_core::listview::items_face::{Shown, self, Cell, Mark, Painting};
use sake_user32_core::listview::notice::Ask;
use sake_user32_core::listview::rows::wide_bytes;

use super::{API, WM_NOTIFY, state_of, text, then};
use super::view::measure;
use crate::cases::User32Case;
use crate::seq::{Check, Param, Picture, Send, Step};
use crate::{Encoding, User};

/// 問う文字の入れ物の単位の数。
const ROOM: u32 = 260;
/// 描くときに問う知らせの iImage (-1)。
const NO_IMAGE: u32 = u32::MAX;
/// LVS_SHOWSELALWAYS。
const SHOWS_SELECTION: u32 = 0x0008;

/// 一覧を描くときの様子。
fn painting(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Painting, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?;
    let keeps_selection = window.style & SHOWS_SELECTION != 0;
    Ok(Painting { height: window.client().size().1, focused: crate::family::holds_focus(ctx.dll(), hwnd), keeps_selection })
}

/// 画面に入る枡のうち更新の領域に掛かる行を順に描く段。持たない文字の枡は、先に親に問う。
///
/// # 契約
/// - 拒む: [`items_face::cells`] の拒むもの、入れ物を取れなければ `End`
/// - 後: 枡の順の段 @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入れ物を取った後で止まる
pub(super) fn steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let shown = painting(ctx, hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let cells = items_face::cells(list, shown).map_err(|case| unsupported(API, case))?;
    let update = ctx.dll().paints.get(hwnd).ok_or(sake::win::state("描く一覧が無い"))?.update.areas().to_vec();
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let cells = list.repainted(cells, shown, &update);
    let (parent, id, unicode) = (Hwnd(list.parent), list.id, list.unicode);
    let mut missing = Vec::new();
    for cell in &cells {
        missing.push(list.row(cell.item).is_none_or(|row| row.cell(cell.column).is_none()));
    }
    let size = if unicode { wide_bytes(ROOM).ok_or(unsupported(API, User32Case::ListItemForm))? } else { ROOM };
    let mut steps = Vec::new();
    for (&Cell { item, column }, missing) in cells.iter().zip(missing) {
        // 問う知らせの答えは次の段が受け取るので、像は問う前に描く。
        steps.extend(picture(ctx, hwnd, Cell { item, column }, shown)?);
        let lent = if missing { ctx.heap_alloc_zeroed(size)?.ok_or(unsupported(API, User32Case::ListItemForm))? } else { 0 };
        if missing {
            let ask = Ask { item, subitem: column, buffer: lent, room: ROOM, text: true, image: 0, number: NO_IMAGE };
            let lparam = Param::ListAsk { list: hwnd, ask };
            steps.push(Step::Send(Send { hwnd: parent, message: WM_NOTIFY, wparam: Param::Value(id), lparam, check: Check::ListText(0, true) }));
        }
        steps.push(then(hwnd, Act::Cell { item, column, lent }));
    }
    Ok(steps)
}

/// 枡 `cell` の像を描く段。像の無い枡は無い。
fn picture(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, cell: Cell, shown: Painting) -> Result<Option<Step>, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let images = list.images.small;
    let (Some(place), Some(row)) = (list.place(cell, shown), list.row(cell.item)) else {
        return Ok(None);
    };
    let index = row.image;
    let Some(at) = items_face::image_at(place).filter(|_| images != 0) else {
        return Ok(None);
    };
    let (Ok(x), Ok(y)) = (i32::try_from(at.x), i32::try_from(at.y)) else {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    };
    let selected = place.mark == Mark::Lit;
    Ok(Some(Step::Image(Picture { window: hwnd, images, index, x, y, selected })))
}

/// `units` の ANSI のバイトと、一覧のフォントでの大きさ。
fn sized(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, units: &[u16]) -> Result<(Vec<u8>, Size<u32>), End> {
    let bytes = codepage::ansi(units, ctx.core().code_page).ok_or(unsupported(API, User32Case::VisibleControlRepaint))?;
    let (width, height) = measure(ctx, hwnd, &bytes)?;
    Ok((bytes, Size { width: width.unsigned_abs(), height: height.unsigned_abs() }))
}

/// 枡 `cell` を描く。`lent` が 0 でなければ文字は親の指した `given`、他は一覧の持つ文字。無くなった項目は描かない。
///
/// # 契約
/// - 拒む: 文字を読めないか ANSI にできないか、[`items_face::cell_ops`] の拒むもの、描けなければ `End`
/// - 後: 一覧のフォントで枡に文字を描く @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, given: u32, cell: Cell, lent: u32) -> Result<Vec<Step>, End> {
    let shown = painting(ctx, hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let (unicode, place) = (list.unicode, list.place(cell, shown));
    let held = list.row(cell.item).and_then(|row| row.cell(cell.column).cloned());
    let units = if lent == 0 {
        held
    } else {
        let encoding = if unicode { Encoding::Wide } else { Encoding::Ansi };
        let Ok(units) = text::read(ctx, given, encoding)? else {
            return Err(unsupported(API, User32Case::UnreadableWritableMemory));
        };
        if !ctx.heap_free(lent) {
            return Err(sake::win::state("貸した入れ物を返せない"));
        }
        Some(units)
    };
    let (Some(units), Some(place)) = (units, place) else {
        return Ok(Vec::new());
    };
    let (bytes, extent) = sized(ctx, hwnd, &units)?;
    let room = items_face::room(place);
    let shown = if i64::from(extent.width) > room {
        let units = cut::cut(&units, room, |start| Ok::<i64, End>(i64::from(sized(ctx, hwnd, start)?.1.width)))?;
        let (bytes, cut) = sized(ctx, hwnd, &units)?;
        Shown { bytes, extent: cut, whole: extent.width }
    } else {
        Shown { bytes, extent, whole: extent.width }
    };
    let draws = items_face::cell_ops::<Hgdi>(place, shown).map_err(|case| unsupported(API, case))?;
    super::view::drawn(ctx, hwnd, hwnd, draws)?;
    Ok(Vec::new())
}
