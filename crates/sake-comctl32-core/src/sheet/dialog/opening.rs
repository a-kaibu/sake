//! シートを開く: 枠のひな形、題名、タブ、始めのページの生成。

use sake_save::Save;
use sake_winapi::guest::Va;

use super::messages::{PAGE_FLAGS, PSCB_INITIALIZED, PSCB_PRECREATE, PSPCB_CREATE, TAB_CLASS, TCIF_TEXT, TCM_INSERTITEMA, TCM_INSERTITEMW, TCM_SETCURSEL, WM_GETFONT, WM_SETFONT, WS_EX_NOPARENTNOTIFY};
use super::{
    After, Export, Frame, Next, Open, Procedure, Returns, Sheet, Sheets, Slot, Target, Told, allocate, call, call_after, closing, copy_of, guest_call, handles, page_fields, placing, refused, value, words,
};
use crate::cases::Comctl32Case;
use crate::sheet::{layout, template};

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 枠のひな形のブロックを取った。
    Framed { sheet: Sheet },
    /// PSCB_PRECREATE が戻った。`block` は枠のひな形。
    Precreated { sheet: Sheet, block: u32 },
    /// WM_INITDIALOG へ渡す欄のブロックを取った。
    Cookie { sheet: Sheet, block: u32 },
    /// `PropSheetDlgProc` の番地が分かった。
    Procedured { sheet: Sheet, block: u32, cookie: u32 },
    /// SetWindowText が戻った。
    Titled { sheet: Sheet, hwnd: u32 },
    /// タブの長方形のブロックを取った。
    Sized { sheet: Sheet, hwnd: u32 },
    /// MapDialogRect が戻った。`rect` はタブの長方形。
    Mapped { sheet: Sheet, hwnd: u32, rect: u32 },
    /// タブのクラスの名前のブロックを取った。`area` はタブの長方形。
    Classed { sheet: Sheet, hwnd: u32, area: layout::Area },
    /// CreateWindowExA がタブを作った。`class` はクラスの名前。
    Tabbed { sheet: Sheet, hwnd: u32, class: u32 },
    /// ダイアログの WM_GETFONT が戻った。
    Fonted { sheet: Sheet, hwnd: u32, tab: u32 },
    /// タブの WM_SETFONT が戻った。
    Ready { sheet: Sheet, hwnd: u32 },
    /// TCITEMA のブロックを取った。
    Itemized { sheet: Sheet, hwnd: u32, index: u32 },
    /// タブの TCM_INSERTITEM が戻った。`item` は TCITEMA。
    Inserted { sheet: Sheet, hwnd: u32, item: u32, index: u32 },
    /// 呼び返しの無いシートがタブの見出しのブロックを返した。
    Uncalled { sheet: Sheet, hwnd: u32 },
    /// PSCB_INITIALIZED が戻った。
    Initialized { sheet: Sheet, hwnd: u32 },
    /// 0 でない始めのページのタブを TCM_SETCURSEL で選んだ。
    Picked { sheet: Sheet, hwnd: u32 },
    /// ページの PSPCB_CREATE が戻った。
    Allowed { sheet: Sheet, hwnd: u32 },
    /// CreateDialogIndirectParam がページを作った。
    Created { sheet: Sheet, hwnd: u32 },
    /// 長方形を受けるブロックを取った。
    Scratched { sheet: Sheet, hwnd: u32, page: u32 },
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    // 答えの値の無い頼みの後。
    match stage {
        Stage::Uncalled { sheet, hwnd } => return initialized(state, sheet, hwnd),
        Stage::Framed { .. } | Stage::Precreated { .. } | Stage::Cookie { .. } | Stage::Procedured { .. } | Stage::Titled { .. } | Stage::Sized { .. } | Stage::Mapped { .. } | Stage::Classed { .. } | Stage::Tabbed { .. } | Stage::Fonted { .. } | Stage::Ready { .. } | Stage::Itemized { .. } | Stage::Inserted { .. } | Stage::Initialized { .. } | Stage::Picked { .. } | Stage::Allowed { .. } | Stage::Created { .. } | Stage::Scratched { .. } => {}
    }
    let result = value(reply)?;
    match stage {
        Stage::Framed { sheet } if sheet.callback == 0 => precreated(state, sheet, result),
        Stage::Framed { sheet } => precreate(sheet, result),
        Stage::Precreated { sheet, block } => precreated(state, sheet, block),
        Stage::Cookie { sheet, block } => Ok(sake_winapi::step::Step::Ask(super::Request::Procedure, Stage::Procedured { sheet, block, cookie: result }.into())),
        Stage::Procedured { sheet, block, cookie } => {
            let open = Export::DialogBox { wide: sheet.wide };
            call(open, vec![sheet.instance, block, 0, result, cookie], closing::Stage::Closed { block, cookie, list: sheet.list, count: sheet.pages, owned: sheet.owned })
        }
        Stage::Titled { sheet, hwnd } => allocate(Vec::new(), super::bytes_of(&template::TAB_UNITS), Stage::Sized { sheet, hwnd }),
        Stage::Sized { sheet, hwnd } => call(Export::MapDialogRect, vec![hwnd, result], Stage::Mapped { sheet, hwnd, rect: result }),
        Stage::Mapped { sheet, hwnd, rect } => {
            let [left, top, right, bottom] = words::<4>(&mut state.guest, rect)?.map(u32::cast_signed);
            let area = layout::area_of(layout::Edges { left, top, right, bottom });
            allocate(vec![(rect, "タブの長方形")], TAB_CLASS.to_vec(), Stage::Classed { sheet, hwnd, area })
        }
        Stage::Classed { sheet, hwnd, area } => {
            // クラスの名前の終わりの 0 を、空の題名にする。
            let empty = result.wrapping_add(15);
            let args = vec![
                WS_EX_NOPARENTNOTIFY, result, empty, template::TAB_STYLE, area.x.cast_unsigned(), area.y.cast_unsigned(),
                area.size.width.cast_unsigned(), area.size.height.cast_unsigned(), hwnd, template::TAB_ID, sheet.instance, 0,
            ];
            call(Export::CreateWindow, args, Stage::Tabbed { sheet, hwnd, class: result })
        }
        Stage::Tabbed { sheet, hwnd, class } => {
            let free = vec![(class, "タブのクラスの名前")];
            call_after(free, Target::Export(Export::Send), vec![hwnd, WM_GETFONT, 0, 0], Stage::Fonted { sheet, hwnd, tab: result }.into())
        }
        Stage::Fonted { sheet, hwnd, tab } => call(Export::Send, vec![tab, WM_SETFONT, result, 0], Stage::Ready { sheet, hwnd }),
        Stage::Ready { sheet, hwnd } => insert_tab(state, Vec::new(), sheet, hwnd, 0),
        Stage::Itemized { sheet, hwnd, index } => {
            let message = if sheet.wide { TCM_INSERTITEMW } else { TCM_INSERTITEMA };
            let args = vec![hwnd, template::TAB_ID, message, index, result];
            call(Export::SendItem { wide: sheet.wide }, args, Stage::Inserted { sheet, hwnd, item: result, index })
        }
        Stage::Inserted { sheet, hwnd, item, index } => {
            let free = vec![(item, "タブの見出しの TCITEMA")];
            let next = index.saturating_add(1);
            if next < sheet.pages {
                return insert_tab(state, free, sheet, hwnd, next);
            }
            if sheet.callback == 0 {
                return super::give_back(free, Stage::Uncalled { sheet, hwnd });
            }
            call_after(free, Target::Guest(sheet.callback), vec![hwnd, PSCB_INITIALIZED, 0], Stage::Initialized { sheet, hwnd }.into())
        }
        // 呼び返しの無いシートは PSCB_INITIALIZED の後と同じ所へ進む (上で答えの前に振り分ける)。
        Stage::Initialized { sheet, hwnd } | Stage::Uncalled { sheet, hwnd } => initialized(state, sheet, hwnd),
        Stage::Picked { sheet, hwnd } => allow(state, sheet, hwnd),
        Stage::Allowed { sheet, hwnd } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            create_page(state, sheet, hwnd, Stage::Created { sheet, hwnd })
        }
        Stage::Created { sheet, hwnd } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            let mut pages = slots(state, sheet)?;
            if let Some(shown) = pages.get_mut(sake_num::host_len(sheet.start)) {
                shown.window = result;
            }
            state.sheets.insert(hwnd, Open { page: result, shown: None, applied: false, pages, switching: false, hidden: 0 });
            allocate(Vec::new(), vec![0; 32], Stage::Scratched { sheet, hwnd, page: result })
        }
        Stage::Scratched { sheet, hwnd, page } => {
            let nothing = layout::Extent { width: 0, height: 0 };
            let frame = Frame { sheet, hwnd, page, scratch: result, template: nothing, window: nothing, left: 0, top: 0, after: After::Opening };
            call(Export::WindowRect, vec![page, result], placing::Stage::PageMeasured { frame })
        }
    }
}

/// PSCB_PRECREATE の呼び返しを呼ぶ。
fn precreate(sheet: Sheet, block: u32) -> Procedure {
    guest_call(sheet.callback, vec![0, PSCB_PRECREATE, block], Stage::Precreated { sheet, block })
}

/// タブを作り終えた後: 0 でない始めのページならそのタブを選んでから、始めのページを作る。
///
/// # 契約
/// - 後: TCM_SETCURSEL か PSPCB_CREATE @test(sake::guests sheetpages::the_default_host_matches_windows)
fn initialized(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32) -> Procedure {
    // 始めのページのタブは PSCB_INITIALIZED の後に選ぶ (guest/sheetpages.golden の started)。
    if sheet.start != 0 {
        let args = vec![hwnd, template::TAB_ID, TCM_SETCURSEL, sheet.start, 0];
        return call(Export::SendItem { wide: sheet.wide }, args, Stage::Picked { sheet, hwnd });
    }
    allow(state, sheet, hwnd)
}

/// 始めのページの PSPCB_CREATE を呼ぶ。
fn allow(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32) -> Procedure {
    let [_, _, _, _, _, _, _, _, callback, _] = page_fields(&mut state.guest, sheet.page)?;
    guest_call(callback, vec![0, PSPCB_CREATE, sheet.page], Stage::Allowed { sheet, hwnd })
}

/// PSCB_PRECREATE の後: 呼び返しが書き換えた枠のひな形からタブを除いて、WM_INITDIALOG へ渡す欄を置く。
///
/// # 契約
/// - 拒む: 読めないひな形、部品を変えたひな形
/// - 後: 欄のブロックを取る @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 失敗: 変えうる メモリ — ひな形を書いた後で止まる
fn precreated(state: &mut Sheets<'_>, sheet: Sheet, block: u32) -> Procedure {
    let length = sake_num::host_len(u32::try_from(template::frame().len()).map_err(|_| refused(Comctl32Case::OutOfHeap))?);
    let found = state.guest.read_vec(Va::new(block), length).map_err(|_| refused(Comctl32Case::SheetShape))?;
    let dialog = template::without_tab(&found).ok_or_else(|| refused(Comctl32Case::SheetChangedItems))?;
    state.guest.write(Va::new(block), &dialog).map_err(|_| refused(Comctl32Case::OutOfHeap))?;
    let cookie = super::bytes_of(&[sheet.instance, sheet.caption, sheet.callback, sheet.page, sheet.list, sheet.pages, u32::from(sheet.wide), sheet.start, sheet.larger, u32::from(sheet.apply), sheet.owned]);
    allocate(Vec::new(), cookie, Stage::Cookie { sheet, block })
}

/// シート `sheet` の全てのページ (まだウィンドウは無い)。
///
/// # 契約
/// - 拒む: 読めない配列と、知らないページのハンドル
/// - 後: ページの数だけの写し @test(sake::guests sheettabs::the_default_host_matches_windows)
fn slots(state: &mut Sheets<'_>, sheet: Sheet) -> Result<Vec<Slot>, sake_winapi::step::Halt> {
    // ページが一つのシートは始めのページの写しだけを持てばよい。
    if sheet.pages == 1 {
        return Ok(vec![Slot { copy: sheet.page, window: 0 }]);
    }
    let found = handles(&mut state.guest, sheet.list, sheet.pages)?;
    found.into_iter().map(|handle| copy_of(state.pages, handle).map(|copy| Slot { copy, window: 0 })).collect()
}

/// `index` 番目のタブの見出しの TCITEMA を置く。
///
/// # 契約
/// - 拒む: 読めないページ
/// - 後: TCITEMA のブロックを取る @test(sake::guests sheettabs::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
fn insert_tab(state: &mut Sheets<'_>, free: Returns, sheet: Sheet, hwnd: u32, index: u32) -> Procedure {
    let copy = if index == sheet.start {
        sheet.page
    } else {
        let found = handles(&mut state.guest, sheet.list, sheet.pages)?;
        let handle = found.get(sake_num::host_len(index)).copied().ok_or_else(|| refused(Comctl32Case::SheetPages))?;
        copy_of(state.pages, handle)?
    };
    let [_, _, _, _, _, title, ..] = page_fields(&mut state.guest, copy)?;
    let item = super::bytes_of(&[TCIF_TEXT, 0, 0, title, 0, 0, 0]);
    allocate(free, item, Stage::Itemized { sheet, hwnd, index })
}

/// ページのひな形の様式を書き換えて、ページのダイアログを作る。
///
/// # 契約
/// - 拒む: 測った旗と様式の他のページ
/// - 後: CreateDialogIndirectParam の呼び出し (lParam はページの写し) @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
/// - 失敗: 変えうる メモリ — ひな形を書いた後で止まる
pub(super) fn create_page(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32, next: impl Into<Next>) -> Procedure {
    let shape = || refused(Comctl32Case::SheetPageShape);
    let [_, flags, instance, pointer, _, _, proc, ..] = page_fields(&mut state.guest, sheet.page)?;
    if flags != PAGE_FLAGS {
        return Err(shape());
    }
    let [given] = words::<1>(&mut state.guest, pointer)?;
    let style = template::page_style(given).ok_or_else(shape)?;
    state.guest.write(Va::new(pointer), &style.to_le_bytes()).map_err(|_| shape())?;
    call(Export::CreateDialog { wide: sheet.wide }, vec![instance, pointer, hwnd, proc, sheet.page], next)
}
