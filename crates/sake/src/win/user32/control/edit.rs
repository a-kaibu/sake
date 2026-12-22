//! 入力欄 (Edit) の文字と選び。
//!
//! Windows 実機 (808 の guest/editchild.ja-golden): 一行の Edit への WM_SETTEXT は文字を替え、親へ WM_COMMAND の EN_UPDATE と EN_CHANGE を
//! この順に送って (隠れていても、使えなくても、文字が変わらなくても) TRUE を返す。空でない文字は最後のエラーを 0 にし、空の文字は変えない。
//! 選びは文字の始めへ戻る。
//!
//! 手続きを替えていない Edit の番地は、GetWindowLongA が user32.dll の入口 (EditProcA)、SetWindowLongA の答えが中の手続き (ntdll.dll、ここでは
//! ControlProc) で、違う。どちらも CallWindowProcA で呼べ、EditProcA を据え直した後は両方とも EditProcA を返す (808 で editfocus として測った。
//! docs/measured/user32.md)。

use crate::end::End;
use crate::text::Wide;
use crate::win::api::{Dll, TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::{Family, Hwnd, Role, User};
use crate::win::{Reply, state};
use super::{Control, Kind};
use super::super::seq::{self, Done, Send, Step};

/// EM_GETSEL。
pub(super) const EM_GETSEL: u32 = 0x00B0;
/// EM_GETLIMITTEXT。
pub(super) const EM_GETLIMITTEXT: u32 = 0x00D5;
/// WM_COMMAND。
const WM_COMMAND: u32 = 0x0111;
/// EN_UPDATE。
const EN_UPDATE: u32 = 0x0400;
/// EN_CHANGE。
const EN_CHANGE: u32 = 0x0300;
/// 作ったばかりの一行の Edit が受け取る文字の数の上限。
const LIMIT: u32 = 30000;

/// 隠れた Edit `hwnd` の文字を `text` に替え、親へ知らせる。
///
/// # 契約
/// - 拒む: 複数行 (`multiline`) の Edit、ゲストのクラスでない親の Edit なら `End`
/// - 後: 文字を替え、親へ WM_COMMAND の EN_UPDATE と EN_CHANGE を送って TRUE を返す列を始める。空でない文字なら最後のエラーを 0 にする @test(sake::guests editchild::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を替えた後で列を始める途中で止まる
/// - 順序: 文字 → EN_UPDATE → EN_CHANGE
///
/// 篩型で絞らない: 文字と複数行かはどの値でも (`multiline` は拒み、文字はそのまま持つ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, bool, Wide) -> Result<Reply, End>)]
pub(super) fn set_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, multiline: bool, text: Wide) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("文字を替える Edit が無い"))?;
    let Family::Child { parent, id } = window.family else { return Err(unsupported("ControlProc", User32Case::EditSetText)) };
    if multiline || !ctx.dll().window(parent.0).is_some_and(|owner| owner.role == Role::Guest) {
        return Err(unsupported("ControlProc", User32Case::EditSetText));
    }
    let mut steps = if text.units().is_empty() { Vec::new() } else { vec![Step::Succeed] };
    steps.extend([EN_UPDATE, EN_CHANGE].map(|code| Step::Send(Send::values(parent, WM_COMMAND, code << 16 | id & 0xFFFF, hwnd.0))));
    ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("文字を替える Edit が無い"))?.text = text;
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// Edit `hwnd` の選びと文字の数の上限の問い `message` の答え。
///
/// # 契約
/// - 拒む: フォーカスを持つ Edit (選びが動く) と、二つの問いの他なら `End`
/// - 後: EM_GETSEL は始めの空の選びの 0、EM_GETLIMITTEXT は 30000 @test(sake::guests editchild::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn query(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, message: u32) -> Result<Reply, End> {
    match message {
        EM_GETSEL if ctx.dll().queues.slots().iter().all(|(_, queue)| queue.focus != Some(hwnd)) => Ok(Reply::Return(0)),
        EM_GETLIMITTEXT => Ok(Reply::Return(LIMIT)),
        _ => Err(unsupported("ControlProc", User32Case::UnmeasuredControlMessage)),
    }
}

/// GetWindowLongA (GWL_WNDPROC) の答える、ウィンドウ `hwnd` の手続き。
///
/// # 契約
/// - 拒む: 無いウィンドウは内部の不変条件の違反
/// - 後: 手続きを替えていない一行の Edit なら EditProcA の入口、他は今の手続き @test(sake::guests editchild::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<u32, End>)]
pub(in crate::win::user32) fn shown_proc(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<u32, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("手続きを問うウィンドウが無い"))?;
    let proc = window.proc_addr;
    let edit = matches!(window.role, Role::Control(Control { kind: Kind::Edit { multiline: false, in_combo: false }, .. }));
    if edit && super::own_control(ctx.dll(), hwnd).is_some() {
        return super::super::needs::api_gate(ctx, Dll::Sake, "EditProcA");
    }
    Ok(proc)
}
