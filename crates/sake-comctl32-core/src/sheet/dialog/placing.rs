//! ページのダイアログを作った後、シートとボタンとタブとページを置き直す。

use sake_geom::Rect;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::guest::Va;

use super::{Export, Frame, Procedure, Returns, Sheets, Target, Told, activation, call, call_after, refused, value, words};
use crate::cases::Comctl32Case;
use crate::sheet::{layout, wizard};

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// ページの GetWindowRect が戻った。
    PageMeasured { frame: Frame },
    /// 始めのページより大きいページのあるシートの、大きい方の大きさの MapDialogRect が戻った。
    Widened { frame: Frame },
    /// シートの GetWindowRect が戻った。
    SheetMeasured { frame: Frame },
    /// シートの GetClientRect が戻った。
    ClientMeasured { frame: Frame },
    /// 置き直す `step` 番目のコントロールの GetDlgItem が戻った。
    Found { frame: Frame, step: u32 },
    /// 置き直す `step` 番目の呼び出しが戻った。
    Placed { frame: Frame, step: u32 },
    /// OK のボタンの GetDlgItem が戻った。
    Focusing { frame: Frame },
    /// SetFocus が戻った。
    Focused { frame: Frame },
}

/// `address` の RECT。
fn edges(state: &mut Sheets<'_>, address: u32) -> Result<Rect<i32>, sake_winapi::step::Halt> {
    let [left, top, right, bottom] = words::<4>(&mut state.guest, address)?.map(u32::cast_signed);
    Ok(Rect { left, top, right, bottom })
}

/// ページの大きさ `template` のシートのクライアントの大きさ。
///
/// # 契約
/// - 後: シートの形の置き場の大きさ @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
fn client(frame: Frame) -> Size<i32> {
    if frame.sheet.wizard() { wizard::layout(frame.template, frame.sheet.help).client } else { plan(frame).client }
}

/// タブのシートの置き場。
fn plan(frame: Frame) -> layout::Sheet {
    layout::sheet(frame.template, layout::Shown { apply: frame.sheet.apply, help: frame.sheet.help, icons: frame.sheet.images != 0 })
}

/// ページに合わせてシートを置き直す順。
///
/// # 契約
/// - 後: シートの形の置き直し @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
pub(super) fn moves(frame: Frame) -> Vec<layout::Move> {
    if frame.sheet.wizard() {
        return wizard::moves(&wizard::layout(frame.template, frame.sheet.help), frame.window, frame.sheet.help);
    }
    layout::moves(&plan(frame), frame.window)
}

/// 置き直す `step` 番目。
fn next_move(frame: Frame, step: u32) -> Option<layout::Move> {
    moves(frame).get(sake_num::host_len(step)).copied()
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(super) fn resumed(state: &mut Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    let result = value(reply)?;
    match stage {
        Stage::PageMeasured { frame } => {
            let template = layout::area_of(edges(state, frame.scratch)?).size;
            let frame = Frame { template, ..frame };
            if frame.sheet.larger != 0 {
                let larger = frame.sheet.larger;
                let rect = super::bytes_of(&[0, 0, larger & 0xffff, larger >> 16]);
                state.guest.write(Va::new(frame.scratch), &rect).map_err(|_| refused(Comctl32Case::OutOfHeap))?;
                return call(Export::MapDialogRect, vec![frame.hwnd, frame.scratch], Stage::Widened { frame });
            }
            call(Export::WindowRect, vec![frame.hwnd, frame.scratch], Stage::SheetMeasured { frame })
        }
        Stage::Widened { frame } => {
            let template = layout::area_of(edges(state, frame.scratch)?).size;
            call(Export::WindowRect, vec![frame.hwnd, frame.scratch], Stage::SheetMeasured { frame: Frame { template, ..frame } })
        }
        Stage::SheetMeasured { frame } => call(Export::ClientRect, vec![frame.hwnd, frame.scratch.wrapping_add(16)], Stage::ClientMeasured { frame }),
        Stage::ClientMeasured { frame } => {
            let window = edges(state, frame.scratch)?;
            let inner = edges(state, frame.scratch.wrapping_add(16))?;
            let client = client(frame);
            let free = vec![(frame.scratch, "長方形を受けるブロック")];
            place(free, Frame { window: layout::framed(window, inner, client), left: window.left, top: window.top, ..frame }, 0)
        }
        Stage::Found { frame, step } => move_to(Vec::new(), frame, step, result),
        Stage::Placed { frame, step } => place(Vec::new(), frame, step.saturating_add(1)),
        Stage::Focusing { frame } => call(Export::Focus, vec![result], Stage::Focused { frame }),
        Stage::Focused { frame } => {
            if let Some(open) = state.sheets.get_mut(&frame.hwnd) {
                open.shown = Some(frame);
            }
            activation::activate(Vec::new(), frame)
        }
    }
}

/// 置き直す `step` 番目のウィンドウを調べる。終わりなら OK のボタンへ焦点を移す。
///
/// # 契約
/// - 後: GetDlgItem か置き直しの呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
fn place(free: Returns, frame: Frame, step: u32) -> Procedure {
    let Some(next) = next_move(frame, step) else {
        // 始めの焦点は OK か、ウィザードの次へのボタン。
        let button = if frame.sheet.wizard() { wizard::NEXT_ID } else { 1 };
        return call_after(free, Target::Export(Export::Item), vec![frame.hwnd, button], Stage::Focusing { frame }.into());
    };
    match next.target {
        layout::Target::Sheet => move_to(free, frame, step, frame.hwnd),
        layout::Target::Page => move_to(free, frame, step, frame.page),
        layout::Target::Item(id) => call_after(free, Target::Export(Export::Item), vec![frame.hwnd, id], Stage::Found { frame, step }.into()),
    }
}

/// ウィンドウ `target` を、置き直す `step` 番目の場所へ移す。
///
/// # 契約
/// - 拒む: 置き直す順に無い番号
/// - 後: MoveWindow・ShowWindow・SetWindowPos の呼び出し @test(sake::guests sheetpage::the_default_host_matches_windows)
fn move_to(free: Returns, frame: Frame, step: u32, target: u32) -> Procedure {
    let next = next_move(frame, step).ok_or_else(|| refused(Comctl32Case::SheetPages))?;
    let placed = Stage::Placed { frame, step }.into();
    let words = |area: layout::Area| [area.x, area.y, area.size.width, area.size.height].map(i32::cast_unsigned);
    let (export, args) = match next.act {
        layout::Act::Put(area) => {
            let [x, y, width, height] = words(area);
            // シートは今の左上のまま大きさだけを変える。
            let (x, y) = if next.target == layout::Target::Sheet { (frame.left.cast_unsigned(), frame.top.cast_unsigned()) } else { (x, y) };
            (Export::Move, vec![target, x, y, width, height, 0])
        }
        layout::Act::Hide => (Export::Show, vec![target, 0]),
        layout::Act::Raise(area) => {
            let [x, y, width, height] = words(area);
            (Export::Position, vec![target, 0, x, y, width, height, 0])
        }
    };
    call_after(free, Target::Export(export), args, placed)
}
