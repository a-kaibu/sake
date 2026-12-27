//! PropertySheetA と PropertySheetW の入口と、題名を置くところ。

use super::*;

/// PropertySheetA(header)。
///
/// # 契約
/// - 拒む: [`open_sheet`] の拒むもの
/// - 後: A のページのシートを開く @test(sake::guests sheetinit::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn property_sheet_a(ctx: &mut Ctx<'_, '_, Comctl32>, (header,): (Va,)) -> Result<Reply, End> {
    open_sheet(ctx, header, false)
}

/// PropertySheetW(header)。
///
/// # 契約
/// - 拒む: [`open_sheet`] の拒むもの
/// - 後: 題名とタブの見出しとページが UTF-16 のシートを開く。枠のダイアログは ANSI @test(sake::guests sheetwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn property_sheet_w(ctx: &mut Ctx<'_, '_, Comctl32>, (header,): (Va,)) -> Result<Reply, End> {
    open_sheet(ctx, header, true)
}

/// PROPSHEETHEADER `header` のシートを開く (`wide` は PropertySheetW)。
///
/// # 契約
/// - 拒む: 測った形 (持ち主の無い、PSH_USECALLBACK だけの、ハンドルのページ) の他と、シートと違う A・W のページなら `End`
/// - 後: 枠のひな形を作り、PSCB_PRECREATE を呼ぶ @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ひな形のブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Va, bool) -> Result<Reply, End>)]
fn open_sheet(ctx: &mut Ctx<'_, '_, Comctl32>, header: Va, wide: bool) -> Result<Reply, End> {
    let [_size, flags, parent, instance, _icon, caption, pages, start, list, callback] = words::<10>(ctx, header.get())?;
    if flags != PSH_USECALLBACK || parent != 0 || callback == 0 {
        return Err(unsupported(API, Comctl32Case::SheetShape));
    }
    if pages == 0 || start != 0 {
        return Err(unsupported(API, Comctl32Case::SheetPages));
    }
    // シートの大きさは始めのページから決める。大きさの違うページの混じる形は測っていない。
    let mut copies = Vec::new();
    for handle in handles(ctx, list, pages)? {
        if wide_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))? != wide {
            return Err(unsupported(API, Comctl32Case::MixedPages));
        }
        copies.push(copy_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))?);
    }
    let page = copies.first().copied().ok_or(unsupported(API, Comctl32Case::SheetPages))?;
    let size = extent_of(ctx, page)?;
    for copy in copies {
        if extent_of(ctx, copy)? != size {
            return Err(unsupported(API, Comctl32Case::SheetPages));
        }
    }
    let block = block_of(ctx, API, &template::frame())?;
    let sheet = Sheet { instance, caption, callback, page, list, pages, wide };
    Ok(call(callback, vec![0, PSCB_PRECREATE, block], opening::Stage::Precreated { sheet, block }))
}

/// シート `hwnd` に題名を置く。枠のダイアログは ANSI (guest/sheetwide.golden の unicode の行) なので、W の題名は既定の ANSI
/// コードページのブロックに変えて渡す。
///
/// # 契約
/// - 拒む: W の題名が読めないか、既定の ANSI コードページにできなければ `End`
/// - 後: SetWindowTextA の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Sheet, u32) -> Result<Reply, End>)]
pub(super) fn title_sheet(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet, hwnd: u32) -> Result<Reply, End> {
    let (caption, held) = if sheet.wide {
        let units = read_units(ctx.process(), ctx.env(), sheet.caption, Length::Terminated)?;
        let code_page = ctx.core().code_page;
        let mut bytes = units.and_then(|units| codepage::ansi(&units, code_page)).ok_or(unsupported(API, Comctl32Case::CaptionNotAnsi))?;
        bytes.push(0);
        let block = block_of(ctx, API, &bytes)?;
        (block, block)
    } else {
        (sheet.caption, 0)
    };
    user32(ctx, "SetWindowTextA", vec![hwnd, caption], opening::Stage::Titled { sheet, hwnd, held })
}
