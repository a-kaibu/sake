//! ページのダイアログを作り、シートとボタンとタブとページを置き直す。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_comctl32_core::sheet::{layout, template};

use crate::Comctl32;
use crate::cases::Comctl32Case;
use super::messages::*;
use super::state::*;
use super::{Stage, user32, words};

/// ページの写し `page` の初めの 10 語。
pub(super) fn page_fields(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<[u32; 10], End> {
    words::<10>(ctx, page)
}

/// `address` の RECT。
pub(super) fn edges(ctx: &mut Ctx<'_, '_, Comctl32>, address: u32) -> Result<layout::Edges, End> {
    let [left, top, right, bottom] = words::<4>(ctx, address)?.map(u32::cast_signed);
    Ok(layout::Edges { left, top, right, bottom })
}

/// ページの大きさ `template` のシートの置き場。
pub(super) fn plan(template: layout::Extent) -> layout::Sheet {
    layout::sheet(template, layout::Shown { apply: true, help: false })
}

/// ページのひな形の様式を書き換えて、ページのダイアログを作る。
///
/// # 契約
/// - 拒む: 測った旗と様式の他のページなら `End`
/// - 後: CreateDialogIndirectParamA の呼び出し (lParam はページの写し) @test(sake::guests sheetpage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ひな形を書いた後で止まる
pub(super) fn create_page(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet, hwnd: u32, stage: Stage) -> Result<Reply, End> {
    let [_, flags, instance, pointer, _, _, proc, ..] = page_fields(ctx, sheet.page)?;
    if flags != PAGE_FLAGS {
        return Err(unsupported(API, Comctl32Case::SheetPageShape));
    }
    let [given] = words::<1>(ctx, pointer)?;
    let style = template::page_style(given).ok_or(unsupported(API, Comctl32Case::SheetPageShape))?;
    sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(pointer), &style.to_le_bytes()), API, Comctl32Case::SheetPageShape)?;
    user32(ctx, "CreateDialogIndirectParamA", vec![instance, pointer, hwnd, proc, sheet.page], stage)
}

/// 置き直す `step` 番目のウィンドウを調べる。終わりなら OK のボタンへ焦点を移す。
///
/// # 契約
/// - 後: GetDlgItem か置き直しの呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(super) fn place(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame, step: u32) -> Result<Reply, End> {
    let Some(next) = next_move(frame, step) else {
        return user32(ctx, "GetDlgItem", vec![frame.hwnd, 1], Stage::Focusing { frame });
    };
    match next.target {
        layout::Target::Sheet => move_to(ctx, frame, step, frame.hwnd),
        layout::Target::Page => move_to(ctx, frame, step, frame.page),
        layout::Target::Item(id) => user32(ctx, "GetDlgItem", vec![frame.hwnd, id], Stage::Found { frame, step }),
    }
}

/// ウィンドウ `target` を、置き直す `step` 番目の場所へ移す。
///
/// # 契約
/// - 拒む: 置き直す順に無い番号なら `End`
/// - 後: MoveWindow・ShowWindow・SetWindowPos の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(super) fn move_to(ctx: &mut Ctx<'_, '_, Comctl32>, frame: Frame, step: u32, target: u32) -> Result<Reply, End> {
    let next = next_move(frame, step).ok_or(unsupported(API, Comctl32Case::SheetPages))?;
    let stage = Stage::Placed { frame, step };
    let words = |area: layout::Area| [area.x, area.y, area.size.width, area.size.height].map(i32::cast_unsigned);
    match next.act {
        layout::Act::Put(area) => {
            let [x, y, width, height] = words(area);
            // シートは今の左上のまま大きさだけを変える。
            let (x, y) = if next.target == layout::Target::Sheet { (frame.left.cast_unsigned(), frame.top.cast_unsigned()) } else { (x, y) };
            user32(ctx, "MoveWindow", vec![target, x, y, width, height, 0], stage)
        }
        layout::Act::Hide => user32(ctx, "ShowWindow", vec![target, 0], stage),
        layout::Act::Raise(area) => {
            let [x, y, width, height] = words(area);
            user32(ctx, "SetWindowPos", vec![target, 0, x, y, width, height, 0], stage)
        }
    }
}

/// 置き直す `step` 番目。
pub(super) fn next_move(frame: Frame, step: u32) -> Option<layout::Move> {
    layout::moves(&plan(frame.template), frame.window).get(sake::guest::host_len(step)).copied()
}
