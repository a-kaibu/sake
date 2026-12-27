//! シートを開く: 枠のひな形、題名、タブ、始めのページの生成。

use super::*;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSCB_PRECREATE が戻った。`block` は枠のひな形。
    #[save(1)]
    Precreated {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        block: u32,
    },
    /// SetWindowTextA が戻った。
    #[save(2)]
    Titled {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        /// ANSI に変えた題名のブロック (変えていなければ 0)。
        #[save(3, absent = 0)]
        held: u32,
    },
    /// MapDialogRect が戻った。`rect` はタブの長方形。
    #[save(3)]
    Mapped {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        rect: u32,
    },
    /// CreateWindowExA がタブを作った。`class` はクラスの名前。
    #[save(4)]
    Tabbed {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        class: u32,
    },
    /// ダイアログの WM_GETFONT が戻った。
    #[save(5)]
    Fonted {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        tab: u32,
    },
    /// タブの WM_SETFONT が戻った。
    #[save(6)]
    Ready {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// 始めのページの写しを持たない保存で、PSCB_INITIALIZED が戻った。
    #[save(7)]
    Pageless,
    /// PSCB_INITIALIZED が戻った。
    #[save(8)]
    Initialized {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// タブの TCM_INSERTITEMA が戻った。`item` は TCITEMA。
    #[save(9)]
    Inserted {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        item: u32,
        /// 差したタブの番号。
        #[save(4, absent = 0)]
        index: u32,
    },
    /// ページの PSPCB_CREATE が戻った。
    #[save(10)]
    Allowed {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// CreateDialogIndirectParamA がページを作った。
    #[save(11)]
    Created {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Precreated { sheet, block } => {
            let length = u32::try_from(template::frame().len()).map_err(|_| unsupported(API, Comctl32Case::OutOfHeap))?;
            let found = read_bytes(ctx.process(), ctx.env(), block, Length::Counted(length))?
                .ok_or(unsupported(API, Comctl32Case::SheetShape))?;
            let dialog = template::without_tab(&found).ok_or(unsupported(API, Comctl32Case::SheetChangedItems))?;
            sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &dialog), API, Comctl32Case::OutOfHeap)?;
            let cookie = block_of(ctx, API, &[sheet.instance, sheet.caption, sheet.callback, sheet.page, sheet.list, sheet.pages, u32::from(sheet.wide)].map(u32::to_le_bytes).concat())?;
            let proc = ctx.whole().0.api_gate(Dll::Sakecomctl32, "PropSheetDlgProc")?;
            user32(ctx, "DialogBoxIndirectParamA", vec![sheet.instance, block, 0, proc, cookie], closing::Stage::Closed { block, cookie, list: sheet.list, count: sheet.pages })
        }
        Stage::Titled { sheet, hwnd, held } => {
            if held != 0 {
                ctx.heap_return(held, "シートの題名")?;
            }
            let rect = block_of(ctx, API, &template::TAB_UNITS.map(u32::to_le_bytes).concat())?;
            user32(ctx, "MapDialogRect", vec![hwnd, rect], Stage::Mapped { sheet, hwnd, rect })
        }
        Stage::Mapped { sheet, hwnd, rect } => {
            let [left, top, right, bottom] = words::<4>(ctx, rect)?.map(u32::cast_signed);
            ctx.heap_return(rect, "タブの長方形")?;
            let area = layout::area_of(layout::Edges { left, top, right, bottom });
            let class = block_of(ctx, API, TAB_CLASS)?;
            // クラスの名前の終わりの 0 を、空の題名にする。
            let empty = class.wrapping_add(15);
            let args = vec![
                WS_EX_NOPARENTNOTIFY, class, empty, template::TAB_STYLE, area.x.cast_unsigned(), area.y.cast_unsigned(),
                area.size.width.cast_unsigned(), area.size.height.cast_unsigned(), hwnd, template::TAB_ID, sheet.instance, 0,
            ];
            user32(ctx, "CreateWindowExA", args, Stage::Tabbed { sheet, hwnd, class })
        }
        Stage::Tabbed { sheet, hwnd, class } => {
            ctx.heap_return(class, "タブのクラスの名前")?;
            user32(ctx, "SendMessageA", vec![hwnd, WM_GETFONT, 0, 0], Stage::Fonted { sheet, hwnd, tab: result })
        }
        Stage::Fonted { sheet, hwnd, tab } => user32(ctx, "SendMessageA", vec![tab, WM_SETFONT, result, 0], Stage::Ready { sheet, hwnd }),
        Stage::Ready { sheet, hwnd } => insert_tab(ctx, sheet, hwnd, 0),
        Stage::Inserted { sheet, hwnd, item, index } => {
            ctx.heap_return(item, "タブの見出しの TCITEMA")?;
            let next = index.saturating_add(1);
            if next < sheet.pages {
                return insert_tab(ctx, sheet, hwnd, next);
            }
            Ok(call(sheet.callback, vec![hwnd, PSCB_INITIALIZED, 0], Stage::Initialized { sheet, hwnd }))
        }
        // ページの写しが NULL なのは、写しを持たない保存から続けたシート。
        Stage::Pageless | Stage::Initialized { sheet: Sheet { page: 0, .. }, .. } => Err(unsupported(API, Comctl32Case::SheetPages)),
        Stage::Initialized { sheet, hwnd } => {
            let [_, _, _, _, _, _, _, _, callback, _] = page_fields(ctx, sheet.page)?;
            Ok(call(callback, vec![0, PSPCB_CREATE, sheet.page], Stage::Allowed { sheet, hwnd }))
        }
        Stage::Allowed { sheet, hwnd } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            create_page(ctx, sheet, hwnd, Stage::Created { sheet, hwnd })
        }
        Stage::Created { sheet, hwnd } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::SheetRefusedPage));
            }
            let mut pages = slots(ctx, sheet)?;
            if let Some(first) = pages.first_mut() {
                first.window = result;
            }
            ctx.dll_mut().sheets.insert(hwnd, Open { page: result, shown: None, applied: false, pages, switching: false, hidden: 0 });
            let scratch = block_of(ctx, API, &[0; 32])?;
            let nothing = layout::Extent { width: 0, height: 0 };
            let frame = Frame { sheet, hwnd, page: result, scratch, template: nothing, window: nothing, left: 0, top: 0, after: After::Opening };
            user32(ctx, "GetWindowRect", vec![result, scratch], placing::Stage::PageMeasured { frame })
        }
    }
}

/// シート `sheet` の全てのページ (まだウィンドウは無い)。
///
/// # 契約
/// - 拒む: 読めない配列と、知らないページのハンドルは `End`
pub(super) fn slots(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet) -> Result<Vec<Slot>, End> {
    // ページが一つのシートは始めのページの写しだけを持てばよい。
    if sheet.pages == 1 {
        return Ok(vec![Slot { copy: sheet.page, window: 0 }]);
    }
    let found = handles(ctx, sheet.list, sheet.pages)?;
    let copies = found.into_iter().map(|handle| copy_of(ctx, handle));
    copies.map(|copy| copy.map(|copy| Slot { copy, window: 0 }).ok_or(unsupported(API, Comctl32Case::UnknownPage))).collect()
}

/// `index` 番目のタブをページの題名で差す。
///
/// # 契約
/// - 拒む: 読めないページは `End`
/// - 後: TCM_INSERTITEMA (W のシートは TCM_INSERTITEMW) の呼び出し @test(sake::guests sheettabs::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
pub(super) fn insert_tab(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet, hwnd: u32, index: u32) -> Result<Reply, End> {
    let copy = if index == 0 {
        sheet.page
    } else {
        let found = handles(ctx, sheet.list, sheet.pages)?;
        let handle = found.get(sake::guest::host_len(index)).copied().ok_or(unsupported(API, Comctl32Case::SheetPages))?;
        copy_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))?
    };
    let [_, _, _, _, _, title, ..] = page_fields(ctx, copy)?;
    let item = block_of(ctx, API, &[TCIF_TEXT, 0, 0, title, 0, 0, 0].map(u32::to_le_bytes).concat())?;
    let (send, message) = if sheet.wide { ("SendDlgItemMessageW", TCM_INSERTITEMW) } else { ("SendDlgItemMessageA", TCM_INSERTITEMA) };
    user32(ctx, send, vec![hwnd, template::TAB_ID, message, index, item], Stage::Inserted { sheet, hwnd, item, index })
}
