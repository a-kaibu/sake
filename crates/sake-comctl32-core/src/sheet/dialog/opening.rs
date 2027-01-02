//! シートを開く: 枠のひな形、題名、タブ、始めのページの生成。

use sake_winapi::encoding::Encoding;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::messages::{PSCB_INITIALIZED, PSCB_PRECREATE, PSH_PROPTITLE, PSP_USECALLBACK, PSPCB_CREATE, RESOURCE_ERROR, TAB_CLASS, TCM_SETCURSEL, WM_GETFONT, WM_SETFONT, WS_EX_NOPARENTNOTIFY};
use super::discard;
use super::{
    After, Export, Frame, Open, Procedure, Returns, Sheet, Sheets, Target, Told, allocate, call, call_after, closing, guest_call, page_fields, paging, placing, refused, value, words,
};
use crate::cases::Comctl32Case;
use crate::sheet::{layout, template};

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 枠のひな形のブロックを取った。
    Framed { sheet: Sheet },
    /// 持ち主のあるシートが、最後のエラーを消した。`block` は枠のひな形。
    Owned { sheet: Sheet, block: u32 },
    /// PSCB_PRECREATE が戻った。`block` は枠のひな形。
    Precreated { sheet: Sheet, block: u32 },
    /// WM_INITDIALOG へ渡す欄のブロックを取った。
    Cookie { sheet: Sheet, block: u32 },
    /// `PropSheetDlgProc` の番地が分かった。
    Procedured { sheet: Sheet, block: u32, cookie: u32 },
    /// 題名の形の文字列のブロックを取った。
    Composed { sheet: Sheet, hwnd: u32 },
    /// 題名の形の SetWindowText が戻った。`block` は題名の文字列。
    Retitled { sheet: Sheet, hwnd: u32, block: u32 },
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
    Itemized { sheet: Sheet, hwnd: u32, index: u32, encoding: Encoding },
    /// タブの TCM_INSERTITEM が戻った。`item` は TCITEMA。
    Inserted { sheet: Sheet, hwnd: u32, item: u32, index: u32 },
    /// 呼び返しの無いシートがタブの見出しのブロックを返した。
    Uncalled { sheet: Sheet, hwnd: u32 },
    /// 資源のひな形のシートが、タブの見出しのブロックを返した。
    Unnoted { sheet: Sheet, hwnd: u32 },
    /// 資源のひな形のシートが、最後のエラーを置いた。
    Noted { sheet: Sheet, hwnd: u32 },
    /// 持ち主のあるシートの印を付けた。
    Adopted { sheet: Sheet, hwnd: u32 },
    /// 持ち主のあるシートへ SetFocus した。
    Held { sheet: Sheet, hwnd: u32 },
    /// PSCB_INITIALIZED の後の最後のエラーを消した。
    Cleared { sheet: Sheet, hwnd: u32 },
    /// PSCB_INITIALIZED が戻った。
    Initialized { sheet: Sheet, hwnd: u32 },
    /// 0 でない始めのページのタブを TCM_SETCURSEL で選んだ。
    Picked { sheet: Sheet, hwnd: u32 },
    /// 作れなかった始めのページを除いた後、残りの先頭のタブを選ぶ。
    Retried { sheet: Sheet, hwnd: u32 },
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
        Stage::Uncalled { sheet, hwnd } => return Ok(cleared(sheet, hwnd)),
        // 持ち主のあるシートは、始めのページを作る前に活性になる (guest/sheetowned.golden の owner 0x00000006 0)。
        Stage::Cleared { sheet, hwnd } if sheet.parent != 0 && super::modeless::Held::of(&sheet).is_none() => return call(Export::SheetDialog, vec![hwnd], Stage::Adopted { sheet, hwnd }),
        Stage::Cleared { sheet, hwnd } => return initialized(state, sheet, hwnd),
        Stage::Unnoted { sheet, hwnd } => return Ok(sake_winapi::step::Step::Ask(super::Request::SetError(RESOURCE_ERROR), Stage::Noted { sheet, hwnd }.into())),
        Stage::Noted { sheet, hwnd } => return announce(Vec::new(), sheet, hwnd),
        Stage::Owned { sheet, block } => return prepared(state, sheet, block),
        Stage::Retried { sheet, hwnd } => return retried(sheet, hwnd),
        Stage::Framed { .. } | Stage::Composed { .. } | Stage::Retitled { .. } | Stage::Precreated { .. } | Stage::Cookie { .. } | Stage::Procedured { .. } | Stage::Titled { .. } | Stage::Sized { .. } | Stage::Mapped { .. } | Stage::Classed { .. } | Stage::Tabbed { .. } | Stage::Fonted { .. } | Stage::Ready { .. } | Stage::Itemized { .. } | Stage::Inserted { .. } | Stage::Initialized { .. } | Stage::Adopted { .. } | Stage::Held { .. } | Stage::Picked { .. } | Stage::Allowed { .. } | Stage::Created { .. } | Stage::Scratched { .. } => {}
    }
    let result = value(reply)?;
    match stage {
        // 持ち主のあるシートは、PSCB_PRECREATE の前に最後のエラーが 0 になる (guest/sheetowned.golden)。
        Stage::Framed { sheet } if sheet.parent != 0 => Ok(sake_winapi::step::Step::Ask(super::Request::SetError(WinError::SUCCESS), Stage::Owned { sheet, block: result }.into())),
        Stage::Framed { sheet } => prepared(state, sheet, result),
        // 値の無い答えの段は上で振り分ける。
        Stage::Owned { sheet, block } => prepared(state, sheet, block),
        Stage::Retried { sheet, hwnd } => retried(sheet, hwnd),
        Stage::Precreated { sheet, block } => precreated(state, sheet, block),
        Stage::Cookie { sheet, block } => Ok(sake_winapi::step::Step::Ask(super::Request::Procedure, Stage::Procedured { sheet, block, cookie: result }.into())),
        Stage::Procedured { sheet, block, cookie } => {
            let args = vec![sheet.instance, block, sheet.parent, result, cookie];
            if super::modeless::Held::of(&sheet).is_some() {
                super::modeless::hide(state, block)?;
                return call(Export::CreateDialog { encoding: sheet.encoding }, args, super::modeless::Stage::Created { block, cookie });
            }
            let open = Export::DialogBox { encoding: sheet.encoding };
            call(open, args, closing::Stage::Closed { block, cookie, owned: sheet.owned, templates: sheet.templates })
        }
        Stage::Composed { sheet, hwnd } => call(Export::SetWindowText { encoding: sheet.encoding }, vec![hwnd, result], Stage::Retitled { sheet, hwnd, block: result }),
        Stage::Retitled { sheet, hwnd, block } => allocate(vec![(block, "シートの題名の文字列")], super::bytes_of(&template::TAB_UNITS), Stage::Sized { sheet, hwnd }),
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
        Stage::Ready { sheet, hwnd } => paging::insert_tab(state, Vec::new(), sheet, hwnd, 0),
        Stage::Itemized { sheet, hwnd, index, encoding } => paging::insert_item(sheet, hwnd, result, index, encoding),
        Stage::Inserted { sheet, hwnd, item, index } => {
            let free = vec![(item, "タブの見出しの TCITEMA")];
            let next = index.saturating_add(1);
            if next < sheet.pages {
                return paging::insert_tab(state, free, sheet, hwnd, next);
            }
            if sheet.resources && sheet.callback != 0 {
                return super::give_back(free, Stage::Unnoted { sheet, hwnd });
            }
            announce(free, sheet, hwnd)
        }
        // 呼び返しの無いシートは PSCB_INITIALIZED の後と同じ所へ進む (上で答えの前に振り分ける)。
        Stage::Initialized { sheet, hwnd } | Stage::Uncalled { sheet, hwnd } => Ok(cleared(sheet, hwnd)),
        Stage::Cleared { sheet, hwnd } | Stage::Held { sheet, hwnd } => initialized(state, sheet, hwnd),
        Stage::Adopted { sheet, hwnd } => call(Export::Focus, vec![hwnd], Stage::Held { sheet, hwnd }),
        Stage::Unnoted { sheet, hwnd } | Stage::Noted { sheet, hwnd } => announce(Vec::new(), sheet, hwnd),
        Stage::Picked { sheet, hwnd } => allow(state, sheet, hwnd),
        Stage::Allowed { sheet, hwnd } => {
            if result == 0 {
                return discard::start(state, sheet, hwnd);
            }
            {
                let [address, _] = paging::found(state, sheet.templates, sheet.first())?;
                paging::create_page(state, sheet, hwnd, address, Stage::Created { sheet, hwnd })
            }
        }
        Stage::Created { sheet, hwnd } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetRefusedPage));
            }
            let mut pages = paging::slots(state, sheet)?;
            if let Some(shown) = pages.get_mut(sake_num::host_len(sheet.start)) {
                shown.window = result;
                shown.placed = true;
            }
            state.sheets.insert(hwnd, Open { page: result, shown: None, applied: false, pages, active: sheet.start, switching: false, hidden: 0, restart: 0, asked: false, images: sheet.images, modeless: super::modeless::Held::of(&sheet) });
            allocate(Vec::new(), vec![0; 32], Stage::Scratched { sheet, hwnd, page: result })
        }
        Stage::Scratched { sheet, hwnd, page } => {
            let nothing = layout::Extent { width: 0, height: 0 };
            let frame = Frame { sheet, hwnd, page, scratch: result, template: nothing, window: nothing, left: 0, top: 0, after: After::Opening };
            call(Export::WindowRect, vec![page, result], placing::Stage::PageMeasured { frame })
        }
    }
}

/// 作れなかった始めのページを除いた後は、残りの先頭のタブを選び直す (guest/sheetrefused.golden の selected 0)。
fn retried(sheet: Sheet, hwnd: u32) -> Procedure {
    call(Export::SendItem { encoding: sheet.encoding }, vec![hwnd, template::TAB_ID, TCM_SETCURSEL, 0, 0], Stage::Picked { sheet, hwnd })
}

/// シート `hwnd` に題名を付ける。PSH_PROPTITLE の題名は pszCaption の後に ` Properties` を付けたもの (guest/sheethelp.golden)。
///
/// # 契約
/// - 拒む: 読めない題名
/// - 後: SetWindowText か題名のブロック @test(sake::guests sheethelp::the_default_host_matches_windows)
pub(super) fn title(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32) -> Procedure {
    // ウィザードはひな形のタブを持ち、題名はページを見せる時に置く。
    if sheet.wizard() {
        return paging::insert_tab(state, Vec::new(), sheet, hwnd, 0);
    }
    if sheet.options & PSH_PROPTITLE == 0 {
        return call(Export::SetWindowText { encoding: sheet.encoding }, vec![hwnd, sheet.caption], Stage::Titled { sheet, hwnd });
    }
    let bytes = composed(state, sheet.caption, sheet.encoding)?;
    allocate(Vec::new(), bytes, Stage::Composed { sheet, hwnd })
}

/// PSH_PROPTITLE の題名: `caption` の文字に " Properties" を足した NUL 終端の文字列 (`encoding` の文字種)。
///
/// # 契約
/// - 拒む: 読めない文字列
/// - 後: 元の文字と " Properties" と NUL @test(sake::guests sheethelp::the_default_host_matches_windows)
pub(super) fn composed(state: &mut Sheets<'_>, caption: u32, encoding: Encoding) -> Result<Vec<u8>, sake_winapi::step::Halt> {
    let mut bytes = Vec::new();
    let mut at = caption;
    let mut units = Vec::new();
    loop {
        let unit = if encoding == Encoding::Wide {
            u16::from_le_bytes(state.guest.read::<2>(Va::new(at)).map_err(|_| refused(Comctl32Case::SheetShape))?)
        } else {
            u16::from(u8::from_le_bytes(state.guest.read::<1>(Va::new(at)).map_err(|_| refused(Comctl32Case::SheetShape))?))
        };
        if unit == 0 {
            break;
        }
        units.push(unit);
        at = at.wrapping_add(encoding.pick(1, 2));
    }
    for unit in units.into_iter().chain(" Properties".encode_utf16()).chain([0]) {
        let [low, high] = unit.to_le_bytes();
        bytes.push(low);
        if encoding == Encoding::Wide {
            bytes.push(high);
        }
    }
    Ok(bytes)
}

/// 始めのページの PSPCB_CREATE の前に最後のエラーを消す (guest/sheetres.golden の call0 2 0 e=0)。
fn cleared(sheet: Sheet, hwnd: u32) -> sake_winapi::step::Step<super::Request, super::Next> {
    sake_winapi::step::Step::Ask(super::Request::SetError(WinError::SUCCESS), Stage::Cleared { sheet, hwnd }.into())
}

/// `free` のブロックを返して、PSCB_INITIALIZED の呼び返しを呼ぶ。呼び返しが無ければその後へ進む。
fn announce(free: Returns, sheet: Sheet, hwnd: u32) -> Procedure {
    if sheet.callback == 0 {
        return super::give_back(free, Stage::Uncalled { sheet, hwnd });
    }
    call_after(free, Target::Guest(sheet.callback), vec![hwnd, PSCB_INITIALIZED, 0], Stage::Initialized { sheet, hwnd }.into())
}

/// 枠のひな形 `block` のできたシートの PSCB_PRECREATE。呼び返しが無ければその後へ進む。
fn prepared(state: &mut Sheets<'_>, sheet: Sheet, block: u32) -> Procedure {
    if sheet.callback == 0 {
        return precreated(state, sheet, block);
    }
    precreate(sheet, block)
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
        return call(Export::SendItem { encoding: sheet.encoding }, args, Stage::Picked { sheet, hwnd });
    }
    allow(state, sheet, hwnd)
}

/// 始めのページの PSPCB_CREATE を呼ぶ。PSP_USECALLBACK の無いページは呼ばずに作る。
fn allow(state: &mut Sheets<'_>, sheet: Sheet, hwnd: u32) -> Procedure {
    let [_, flags, _, _, _, _, _, _, callback, _] = page_fields(&mut state.guest, sheet.page)?;
    if flags & PSP_USECALLBACK == 0 {
        let [address, _] = paging::found(state, sheet.templates, sheet.first())?;
        return paging::create_page(state, sheet, hwnd, address, Stage::Created { sheet, hwnd });
    }
    guest_call(callback, vec![0, PSPCB_CREATE, sheet.page], Stage::Allowed { sheet, hwnd })
}

/// PSCB_PRECREATE の後: 呼び返しが書き換えた枠のひな形からタブを除いて、WM_INITDIALOG へ渡す欄を置く。
///
/// # 契約
/// - 拒む: 読めないひな形、部品を変えたひな形
/// - 後: 欄のブロックを取る @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 失敗: 変えうる メモリ — ひな形を書いた後で止まる
fn precreated(state: &mut Sheets<'_>, sheet: Sheet, block: u32) -> Procedure {
    let whole = if sheet.wizard() { template::wizard() } else { template::frame(true) };
    let found = state.guest.read_vec(Va::new(block), whole.len()).map_err(|_| refused(Comctl32Case::SheetShape))?;
    let dialog = if sheet.wizard() { template::kept(&found) } else { template::without_tab(&found) };
    let dialog = dialog.ok_or_else(|| refused(Comctl32Case::SheetChangedItems))?;
    state.guest.write(Va::new(block), &dialog).map_err(|_| refused(Comctl32Case::OutOfHeap))?;
    let cookie = super::bytes_of(&[sheet.instance, sheet.caption, sheet.callback, sheet.page, sheet.list, sheet.pages, sheet.encoding.pick(0, 1), sheet.start, sheet.larger, u32::from(sheet.apply), sheet.owned, sheet.templates, u32::from(sheet.resources), sheet.parent, sheet.options, u32::from(sheet.help), sheet.icon]);
    allocate(Vec::new(), cookie, Stage::Cookie { sheet, block })
}
