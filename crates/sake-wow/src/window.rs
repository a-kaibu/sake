//! USER の窓の値 (Get/SetWindowLong・Get/SetWindowWord) と CallWindowProc。
//!
//! 16 ビットの側は手続きを far の番地で持つ。自分の手続きの far の番地は 32 ビットの側の入口に、32 ビットの側の手続き
//! (システムのコントロールの手続きなど) はゲートのセグメントの中の入口にして渡す。

use sake::end::{End, Unsupported};
use sake::win::api::Dll::User32;
use sake::win::api::unsupported;
use sake::win::cases::Win16Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::{Win16, needs};
use sake_win16::layout::signed;
use sake_win16::longs::{self, Field};
use sake_win16::message::Thin;
use sake_win16_core::stack::Arg;
use sake_win16_core::system::{AfterFlat, Procedure, ProcedureKind, Row};

use crate::gate::{Call16, Flat, Reply16};
use crate::guest;
use crate::message::{self, Widened};

/// CallWindowProc の行。受け取った 32 ビットの手続きの入口を直に呼んだときに使う。
pub(crate) fn call_row() -> Result<Row, End> {
    sake_win16::api::named(b"USER", b"CALLWINDOWPROC").map(Row::new).ok_or(state("表に無い CallWindowProc"))
}

/// 32 ビットの側の手続き `proc_addr` の、16 ビットの側へ渡す far の番地。
///
/// # 契約
/// - 拒む: 入口が尽きれば `End`
/// - 後: 0 は 0、16 ビットの手続きの入口はその far の番地、他はゲートのセグメントの中の入口 (同じ手続きには同じ入口) @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<u32, End>)]
pub(crate) fn far_procedure(ctx: &mut Ctx<'_, '_, Win16>, proc_addr: u32) -> Result<u32, End> {
    if proc_addr == 0 {
        return Ok(0);
    }
    if let Some(procedure) = needs::procedure_at(ctx, proc_addr) {
        return Ok(procedure.far);
    }
    ctx.dll_mut().running()?.receive(proc_addr).ok_or(End::Unsupported(Unsupported::TooManyImports))
}

/// 16 ビットの側の手続きの far の番地 `far` の、32 ビットの側の番地。
///
/// # 契約
/// - 拒む: 入口が尽きれば `End`
/// - 後: 0 は 0、[`far_procedure`] の作った入口は元の手続き、他は 16 ビットの手続きを呼ぶ入口 @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<u32, End>)]
pub(crate) fn flat_procedure(ctx: &mut Ctx<'_, '_, Win16>, far: u32) -> Result<u32, End> {
    if far == 0 {
        return Ok(0);
    }
    if let Some(proc_addr) = ctx.dll_mut().running()?.received(far) {
        return Ok(proc_addr);
    }
    needs::procedure_address(ctx, Procedure { kind: ProcedureKind::Window, far })
}

/// 32 ビットのウィンドウのモジュールの実体 `instance` の、16 ビットの実体。
///
/// # 契約
/// - 拒む: 番号が尽きれば `End`
/// - 後: プログラムのモジュールはタスクの実体、他は 16 ビットの番号のハンドル @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<u32, End>)]
pub(crate) fn narrow_instance(ctx: &mut Ctx<'_, '_, Win16>, instance: u32) -> Result<u32, End> {
    if instance == ctx.core().image_base().get() {
        return Ok(u32::from(ctx.dll_mut().running()?.instance));
    }
    Ok(u32::from(guest::narrow(ctx, instance)?))
}

/// user32 の `name` を `args` で呼ぶ。
fn flat(name: &'static str, args: Vec<u32>, back: AfterFlat) -> Reply16 {
    Reply16::Flat(Flat { dll: User32, name, args: args.into_iter().map(Arg::Value).collect(), back, keep: Vec::new() })
}

/// 番号の引数の下の 16 ビット。
fn index_of(index: u32) -> Result<u16, End> {
    u16::try_from(index).map_err(|_| state("番号の引数"))
}

/// GetWindowLong。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: GetWindowLongA の値。手続きは far の番地にする @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn get_window_long(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, index] = call.args[..] else { return Err(state("引数の数")) };
    let back = match longs::field(index_of(index)?) {
        Field::Procedure => AfterFlat::Procedure,
        Field::Instance => AfterFlat::Instance,
        Field::Parent => AfterFlat::Handle,
        Field::Id | Field::Plain => AfterFlat::Plain,
    };
    Ok(flat("GetWindowLongA", vec![guest::wide(ctx, hwnd)?, signed(index_of(index)?)], back))
}

/// SetWindowLong。
///
/// # 契約
/// - 拒む: 引数の数が違うか、入口が尽きれば `End`
/// - 後: SetWindowLongA の前の値。手続きは far の番地と入口を替える @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn set_window_long(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, index, value] = call.args[..] else { return Err(state("引数の数")) };
    let (value, back) = match longs::field(index_of(index)?) {
        Field::Procedure => (flat_procedure(ctx, value)?, AfterFlat::Procedure),
        Field::Instance | Field::Parent | Field::Id | Field::Plain => (value, AfterFlat::Plain),
    };
    Ok(flat("SetWindowLongA", vec![guest::wide(ctx, hwnd)?, signed(index_of(index)?), value], back))
}

/// GetWindowWord。実体・親・子の番号は 32 ビットでは LONG の欄なので、GetWindowLongA で読む。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: 欄の値の下の語。実体と親は 16 ビットのハンドル @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn get_window_word(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [hwnd, index] = call.args[..] else { return Err(state("引数の数")) };
    let (name, back) = match longs::field(index_of(index)?) {
        Field::Instance => ("GetWindowLongA", AfterFlat::Instance),
        Field::Parent => ("GetWindowLongA", AfterFlat::Handle),
        Field::Id => ("GetWindowLongA", AfterFlat::Plain),
        Field::Procedure | Field::Plain => ("GetWindowWord", AfterFlat::Plain),
    };
    Ok(flat(name, vec![guest::wide(ctx, hwnd)?, signed(index_of(index)?)], back))
}

/// メッセージの引数と先の構造体を広げて、`head` に続けて渡す user32 の `name` の呼び出し。DefWindowProc と同じく、書かれた
/// 構造体は書き戻す。
///
/// # 契約
/// - 拒む: 表に無いメッセージか、読み書きできない番地なら `End`
/// - 後: `name` の呼び出し @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &str, Vec<Arg>, [u32; 3]) -> Result<Flat, End>)]
pub(crate) fn carried(ctx: &mut Ctx<'_, '_, Win16>, name: &'static str, head: Vec<Arg>, [number, word, far]: [u32; 3]) -> Result<Flat, End> {
    let half = |value: u32| u16::try_from(value).map_err(|_| state("16 ビットの引数"));
    let Widened { args: [message, wide, last], back, answers_handle } = message::widen_call(ctx, Thin { message: half(number)?, word: half(word)?, long: far })?;
    let mut args = head;
    args.extend([message, wide, last]);
    let (back, keep) = match back {
        Some(_) => (AfterFlat::Defaulted, vec![number, word, far]),
        None if answers_handle => (AfterFlat::Handle, Vec::new()),
        None => (AfterFlat::Plain, Vec::new()),
    };
    Ok(Flat { dll: User32, name, args, back, keep })
}

/// CallWindowProc。
///
/// # 契約
/// - 拒む: 引数の数が違うか、[`carried`] の拒むものか、入口が尽きれば `End`
/// - 後: 手続きの答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn call_window_proc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [procedure, hwnd, number, word, far] = call.args[..] else { return Err(state("引数の数")) };
    let head = vec![Arg::Value(flat_procedure(ctx, procedure)?), Arg::Value(guest::wide(ctx, hwnd)?)];
    Ok(Reply16::Flat(carried(ctx, "CallWindowProcA", head, [number, word, far])?))
}

/// 最初の引数のウィンドウへ、残りのメッセージと引数を渡す user32 の `name` の呼び出し。
///
/// # 契約
/// - 拒む: 引数の数が違うか、[`carried`] の拒むものなら `End`
/// - 後: `name` の呼び出し @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16, &str) -> Result<Flat, End>)]
pub(crate) fn addressed(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16, name: &'static str) -> Result<Flat, End> {
    let [hwnd, number, word, far] = call.args[..] else { return Err(state("引数の数")) };
    let head = vec![Arg::Value(guest::wide(ctx, hwnd)?)];
    carried(ctx, name, head, [number, word, far])
}

/// SendMessage。
///
/// # 契約
/// - 拒む: [`addressed`] の拒むものなら `End`
/// - 後: 手続きの答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn send_message(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    Ok(Reply16::Flat(addressed(ctx, call, "SendMessageA")?))
}

/// SendDlgItemMessage。
///
/// # 契約
/// - 拒む: 引数の数が違うか、[`carried`] の拒むものなら `End`
/// - 後: コントロールの手続きの答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn send_dlg_item_message(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [dialog, id, number, word, far] = call.args[..] else { return Err(state("引数の数")) };
    let head = vec![Arg::Value(guest::wide(ctx, dialog)?), Arg::Value(signed(index_of(id)?))];
    Ok(Reply16::Flat(carried(ctx, "SendDlgItemMessageA", head, [number, word, far])?))
}

/// PostMessage。積んだメッセージは呼び出しの後に取り出すので、呼び出しの間だけの写しが要る引数は渡せない。
///
/// # 契約
/// - 拒む: 引数の先の写しが要るメッセージか、[`addressed`] の拒むものなら `End`
/// - 後: PostMessageA の答え @test(sake::win16gui a_subclassed_window_keeps_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn post_message(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let mut flat = addressed(ctx, call, "PostMessageA")?;
    // 答えは積めたかどうかで、メッセージの答えではない。
    flat.back = AfterFlat::Plain;
    if flat.args.iter().any(|arg| !matches!(arg, Arg::Value(_))) {
        return Err(unsupported("PostMessage", Win16Case::MessageShape));
    }
    Ok(Reply16::Flat(flat))
}
