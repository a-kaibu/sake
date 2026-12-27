//! ページのダイアログを作り、シートとボタンとタブとページを置き直す。

use super::*;

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// ページの GetWindowRect が戻った。
    #[save(1)]
    PageMeasured {
        #[save(1)]
        frame: Frame,
    },
    /// シートの GetWindowRect が戻った。
    #[save(2)]
    SheetMeasured {
        #[save(1)]
        frame: Frame,
    },
    /// シートの GetClientRect が戻った。
    #[save(3)]
    ClientMeasured {
        #[save(1)]
        frame: Frame,
    },
    /// 置き直す `step` 番目のコントロールの GetDlgItem が戻った。
    #[save(4)]
    Found {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        step: u32,
    },
    /// 置き直す `step` 番目の呼び出しが戻った。
    #[save(5)]
    Placed {
        #[save(1)]
        frame: Frame,
        #[save(2)]
        step: u32,
    },
    /// OK のボタンの GetDlgItem が戻った。
    #[save(6)]
    Focusing {
        #[save(1)]
        frame: Frame,
    },
    /// SetFocus が戻った。
    #[save(7)]
    Focused {
        #[save(1)]
        frame: Frame,
    },
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::PageMeasured { frame } => {
            let template = layout::area_of(edges(ctx, frame.scratch)?).size;
            let frame = Frame { template, ..frame };
            user32(ctx, "GetWindowRect", vec![frame.hwnd, frame.scratch], Stage::SheetMeasured { frame })
        }
        Stage::SheetMeasured { frame } => {
            user32(ctx, "GetClientRect", vec![frame.hwnd, frame.scratch.wrapping_add(16)], Stage::ClientMeasured { frame })
        }
        Stage::ClientMeasured { frame } => {
            let window = edges(ctx, frame.scratch)?;
            let inner = edges(ctx, frame.scratch.wrapping_add(16))?;
            ctx.heap_return(frame.scratch, "長方形を受けるブロック")?;
            let client = plan(frame.template).client;
            place(ctx, Frame { window: layout::framed(window, inner, client), left: window.left, top: window.top, ..frame }, 0)
        }
        Stage::Found { frame, step } => move_to(ctx, frame, step, result),
        Stage::Placed { frame, step } => place(ctx, frame, step.saturating_add(1)),
        Stage::Focusing { frame } => user32(ctx, "SetFocus", vec![result], Stage::Focused { frame }),
        Stage::Focused { frame } => {
            if let Some(open) = ctx.dll_mut().sheets.get_mut(&frame.hwnd) {
                open.shown = Some(frame);
            }
            activate(ctx, frame)
        }
    }
}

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
/// - 後: CreateDialogIndirectParamA (W のシートは CreateDialogIndirectParamW) の呼び出し (lParam はページの写し) @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ひな形を書いた後で止まる
pub(super) fn create_page(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet, hwnd: u32, stage: impl Into<super::Stage>) -> Result<Reply, End> {
    let [_, flags, instance, pointer, _, _, proc, ..] = page_fields(ctx, sheet.page)?;
    if flags != PAGE_FLAGS {
        return Err(unsupported(API, Comctl32Case::SheetPageShape));
    }
    let [given] = words::<1>(ctx, pointer)?;
    let style = template::page_style(given).ok_or(unsupported(API, Comctl32Case::SheetPageShape))?;
    sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(pointer), &style.to_le_bytes()), API, Comctl32Case::SheetPageShape)?;
    let create = if sheet.wide { "CreateDialogIndirectParamW" } else { "CreateDialogIndirectParamA" };
    user32(ctx, create, vec![instance, pointer, hwnd, proc, sheet.page], stage)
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
