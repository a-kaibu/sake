//! ハンドラと未処理の例外の関数が境界の入口へ戻った後と、ゲストが入れ子の登録のハンドラを直接呼んだ所。

use sake_cpu::Reg;
use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::exception::{Touch, Violation, access_violation, violation};
use sake_winapi::guest::OrFault as _;
use sake_winapi::step::Halt;

use super::answers::{Disposition, Nested, after_exception};
use super::block::{Block, Kind, Stage};
use super::bottom::record_at;
use super::dispatch::Delivery;
use super::thread::{Back, Delivering, NO_HANDLER, Outcome, Stack, broken, guest, resume, set_exception_list};

/// 戻った ESP の上の、配送の状態。cdecl のハンドラは 16、cdecl の関数は 4 バイト上、stdcall はちょうどにある。
fn block_above(state: &mut dyn Delivering, esp: u32) -> Result<Option<(u32, Block)>, Halt> {
    for at in [esp.wrapping_add(16), esp.wrapping_add(4), esp] {
        if let Ok(bytes) = guest(state).read::<88>(Va::new(at)).or_fault()?
            && let Some(block) = Block::from_bytes(&bytes, at)
        {
            return Ok(Some((at, block)));
        }
    }
    Ok(None)
}

/// ハンドラか未処理の例外の関数が境界の入口 `gate` へ戻った: 入れ子の登録を外し、答え (EAX) で次を決める。
///
/// # 契約
/// - 後: 配送の状態が無ければアクセス違反を上げる。例外のハンドラの答えなら RtlDispatchException の扱い、未処理の例外の関数の答えなら底の扱い、巻き戻しのハンドラの答えなら巻き戻しを続ける @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sehunhandled::the_default_host_matches_windows) @test(a_delivery_calls_what_the_chain_holds)
///
/// # Errors
///
/// 配送の状態か記録が壊れているか、スレッドの状態に触れない内部の障害。
pub fn exception_returned(state: &mut dyn Delivering, gate: u32) -> Result<Outcome, Halt> {
    let cpu = *state.cpu()?;
    let Some((at, block)) = block_above(state, cpu.reg(Reg::Esp))? else {
        return Ok(Outcome::Raise(violation(gate, Violation { addr: gate, access: Touch::Execute })));
    };
    if matches!(block.stage, Stage::Handler | Stage::Filter) {
        let [head, _, _] = block.frame;
        set_exception_list(state, head)?;
    }
    let record = record_at(state, block.record)?;
    let answer = cpu.reg(Reg::Eax);
    let disposition = Disposition::of(answer);
    let mut delivery = Delivery { at, block, record };
    match (block.kind, block.stage) {
        (Kind::Exception, Stage::Handler) => {
            let next = Stack::of(state)?.registration(state, block.current)?.map(|found| found.next).absent(Absent::NotFound, NO_HANDLER);
            let after = after_exception(&mut delivery.block, &mut delivery.record, disposition, next);
            delivery.save(state)?;
            delivery.finish(state, after)
        }
        (Kind::Exception | Kind::Called, Stage::Filter) => delivery.filter_returned(state, answer),
        (Kind::Unwind | Kind::Final | Kind::Guard, Stage::Handler) => delivery.unwind_returned(state, disposition),
        (Kind::Unwind | Kind::Final | Kind::Guard, Stage::Filter) => Err(broken("巻き戻しが未処理の例外の関数を呼んだ")),
        (Kind::Fatal, Stage::Handler | Stage::Filter) => Err(broken("続けられない失敗の知らせが連なりへ進んだ")),
        (Kind::Called, Stage::Handler) => Err(broken("底のハンドラの呼び出しがハンドラを呼んだ")),
        (Kind::WideText | Kind::AnsiText, Stage::Handler | Stage::Filter) => Err(broken("文字列の例外が連なりのハンドラを呼んだ")),
        (_, Stage::Vectored) => delivery.vectored_returned(state, answer),
        (_, Stage::Continuing) => delivery.continuing_returned(state, answer),
    }
}

/// ゲストが入れ子の登録のハンドラを直接呼んだ (cdecl): 答えを EAX に、配送の文脈を書いて戻る。
///
/// # 契約
/// - 後: 引数の記録のフラグと登録の三つ目の語から答えを決め、配送の文脈を書き、EAX を答えにして戻り先へ戻る。引数を読めなければアクセス違反 @test(sake::guests seh::the_default_host_matches_windows) @test(a_called_nested_handler_answers)
///
/// # Errors
///
/// スレッドの状態が無い内部の障害。
pub fn nested_called(state: &mut dyn Delivering, gate: u32, nested: Nested) -> Result<Outcome, Halt> {
    let esp = state.cpu()?.reg(Reg::Esp);
    let raised = |addr| Ok(Outcome::Raise(violation(gate, Violation { addr, access: Touch::Read })));
    let mut memory = guest(state);
    let Ok([ret, record, frame, _, dispatcher]) = memory.words(Va::new(esp)).or_fault()? else { return raised(esp) };
    let Ok([flags]) = memory.words(Va::new(record).wrapping_add(4)).or_fault()? else { return raised(record) };
    let Ok([establisher]) = memory.words(Va::new(frame).wrapping_add(8)).or_fault()? else { return raised(record) };
    let (disposition, written) = nested.answer(flags, establisher);
    if let Some(value) = written
        && let Err(fault) = memory.write_words(Va::new(dispatcher), &[value]).or_fault()?
    {
        return Ok(Outcome::Raise(access_violation(gate, fault)));
    }
    resume(state, Back { ret, esp: esp.wrapping_add(4) }, disposition.value())
}
