//! 配送と巻き戻しが、連なりとベクタ化されたハンドラをどの順にどの記録で呼び、どこで終わるか。

use proptest::prelude::*;
use sake_cpu::Reg;
use sake_mem::guest::Va;
use sake_winapi::args::{ExceptionCode, Flags, Number};
use sake_winapi::exception::{Detail, Exception};
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::called::halted;
use super::program::{BASE, CHAIN, Call, ESP, FILTER, GATES, HANDLERS, Program, VECTORED, any_chain};
use crate::exception::dispatch::raise;
use crate::exception::print::{Printed, Text};
use crate::exception::record::{EXCEPTION_EXIT_UNWIND, EXCEPTION_NONCONTINUABLE, EXCEPTION_UNWINDING, ExceptionRecord, STATUS_NONCONTINUABLE_EXCEPTION, STATUS_UNWIND};
use crate::exception::requests::{Request, raise_exception, raise_status, report_failure, requested, rtl_unwind};
use crate::exception::thread::{Back, Outcome};

/// 起こす例外の番号と番地。
const CODE: u32 = 0xE000_1234;
const AT: u32 = 0x30_9999;
/// 関数の呼び出し元へ戻る所。
const BACK: Back = Back { ret: 0x30_8888, esp: ESP + 0x20 };
/// EXCEPTION_CONTINUE_EXECUTION。
const CONTINUE: u32 = 0xFFFF_FFFF;

/// 関数の求め `request` を配る。
fn asked(program: &mut Program, request: Request) -> Result<Outcome, Halt> {
    let outcome = requested(program, BACK, request)?;
    program.run(outcome)
}

proptest! {
    /// 例外は、ベクタ化されたハンドラを並んだ順に、次に連なりのハンドラを内側から順に、最初に続けると答えるものまで
    /// 呼ぶ。誰も続けなければ未処理の例外の関数を呼び、それも続けなければ、連なりを巻き戻しの記録で呼び直してから
    /// 例外の番号で終える。続ければ、レジスタは例外の時のまま例外の番地へ戻る。
    #[test]
    fn a_delivery_calls_what_the_chain_holds((handlers, gaps) in any_chain(), listed in 0u32..3, taker in 0usize..12, filter in prop::option::of(any::<u32>()), regs: [u32; 3]) {
        let mut program = Program::new(&handlers, &gaps).map_err(halted)?;
        let chain = program.chain().map_err(halted)?;
        let vectored: Vec<u32> = (0..listed).map(|index| VECTORED.saturating_add(index)).collect();
        program.vectored(&vectored);
        for (reg, value) in [Reg::Eax, Reg::Ebp, Reg::Edi].into_iter().zip(regs) {
            program.cpu.set_reg(reg, value);
        }
        program.filter = filter.map(|_| FILTER);
        let order: Vec<u32> = vectored.iter().chain(&handlers).copied().collect();
        let taken = order.get(taker).copied();
        if let Some(handler) = taken {
            program.answers.insert(handler, if handler < VECTORED { 0 } else { CONTINUE });
        }
        program.answers.insert(FILTER, filter.unwrap_or_default());
        let before = program.cpu;
        let exception = Exception { code: CODE, eip: AT, detail: Detail::Plain };
        let outcome = raise(&mut program, exception).and_then(|outcome| program.run(outcome)).map_err(halted)?;

        let mut want: Vec<(u32, u32, u32)> = order.iter().take(taker.saturating_add(1)).map(|handler| (*handler, CODE, 0)).collect();
        let mut continues = taken.is_some();
        if !continues {
            want.extend(filter.map(|_| (FILTER, CODE, 0)));
            continues = filter.is_some_and(|answer| answer > i32::MAX.unsigned_abs());
        }
        if continues {
            prop_assert_eq!(outcome, Outcome::Run);
            prop_assert_eq!(program.cpu.eip, AT);
            for reg in [Reg::Eax, Reg::Ebp, Reg::Edi, Reg::Esp] {
                prop_assert_eq!(program.cpu.reg(reg), before.reg(reg));
            }
        } else {
            want.extend(handlers.iter().map(|handler| (*handler, STATUS_UNWIND, EXCEPTION_UNWINDING)));
            prop_assert_eq!(outcome, Outcome::End(exception));
        }
        prop_assert_eq!(program.seen(), want);
        // 連なりのハンドラは、自分の登録を渡される。
        for call in &program.calls {
            let place = handlers.iter().position(|handler| *handler == call.handler);
            prop_assert_eq!(call.registration, place.and_then(|place| chain.get(place)).copied());
        }
    }

    /// 呼べない登録 (スタックの外、4 バイトの境でない、呼べないハンドラ、スタックの中のハンドラ) に着いた配送は、
    /// 関数も巻き戻しも無しに終わる。続けられない例外を続けようとしたハンドラには、元を指す別の例外が上がる。
    #[test]
    fn a_broken_chain_ends_without_the_filter((handlers, gaps) in any_chain(), broken in 0usize..4) {
        let mut program = Program::new(&handlers, &gaps).map_err(halted)?;
        program.filter = Some(FILTER);
        let bottom = program.chain().map_err(halted)?.last().copied().unwrap_or(CHAIN);
        let (reg, handler) = [(BASE, GATES.bottom), (bottom.saturating_add(2), GATES.bottom), (bottom, 0x70_0000), (bottom, ESP)].get(broken).copied().unwrap_or((bottom, 0));
        program.write(bottom, &[reg, handler]).map_err(halted)?;
        if reg != bottom {
            // 底の手前へ、壊れた次を指す普通の登録を置く。
            program.write(bottom, &[reg, HANDLERS.saturating_add(99)]).map_err(halted)?;
        }
        let exception = Exception { code: CODE, eip: AT, detail: Detail::Plain };
        let outcome = raise(&mut program, exception).and_then(|outcome| program.run(outcome)).map_err(halted)?;
        prop_assert_eq!(outcome, Outcome::End(exception));
        prop_assert!(program.seen().iter().all(|(handler, code, flags)| *handler < VECTORED && (*code, *flags) == (CODE, 0)));
    }

    /// 巻き戻しは、行き先より内側のハンドラを内側から順に巻き戻しの記録で呼んで外し、行き先で、呼び出し元へ値を
    /// 持って戻る。行き先が無ければ全てを外して、巻き戻しの番号で終える。渡された記録には印を書き足す。
    #[test]
    fn an_unwind_visits_the_chain_up_to_its_target((handlers, gaps) in any_chain(), target in prop::option::of(0usize..6), value: u32, given: bool) {
        let mut program = Program::new(&handlers, &gaps).map_err(halted)?;
        let chain = program.chain().map_err(halted)?;
        let target = target.map(|index| index.min(handlers.len()));
        let reg = target.and_then(|index| chain.get(index)).copied().unwrap_or_default();
        let record = if given { ESP.saturating_add(0x100) } else { 0 };
        if given {
            program.write(record, &[CODE, EXCEPTION_NONCONTINUABLE, 0, AT, 0]).map_err(halted)?;
        }
        let request = rtl_unwind((Va::new(reg), Va::new(0), Va::new(record), Number(value)));
        let outcome = asked(&mut program, request).map_err(halted)?;
        let (code, flags) = if given { (CODE, EXCEPTION_NONCONTINUABLE) } else { (STATUS_UNWIND, 0) };
        let flags = flags | EXCEPTION_UNWINDING | if target.is_none() { EXCEPTION_EXIT_UNWIND } else { 0 };
        let visited: Vec<_> = handlers.iter().take(target.unwrap_or(handlers.len())).map(|handler| (*handler, code, flags)).collect();
        prop_assert_eq!(program.seen(), visited);
        if given {
            prop_assert_eq!(program.words(record).map_err(halted)?, [code, flags]);
        }
        let left = program.chain().map_err(halted)?;
        if let Some(index) = target {
            prop_assert_eq!(outcome, Outcome::Run);
            prop_assert_eq!((program.cpu.eip, program.cpu.reg(Reg::Esp), program.cpu.reg(Reg::Eax)), (BACK.ret, BACK.esp, value));
            prop_assert_eq!(left.as_slice(), chain.get(index..).unwrap_or_default());
        } else {
            prop_assert!(matches!(outcome, Outcome::End(ended) if ended.code == code));
            prop_assert!(left.is_empty());
        }
    }

    /// 関数が上げた例外の記録は、番号、続けられない印だけのフラグ、15 個までの引数、関数の中の番地を持つ。続けられない
    /// 失敗の知らせはベクタ化されたハンドラだけが見る。
    #[test]
    fn a_raised_record_keeps_its_arguments(code: u32, flags: u32, count in 0u32..20, words: [u32; 20], pointed: bool, byte: u32) {
        let mut program = Program::new(&[HANDLERS], &[]).map_err(halted)?;
        program.vectored(&[VECTORED]);
        let arguments = ESP.saturating_add(0x100);
        program.write(arguments, &words).map_err(halted)?;
        let given = Va::new(if pointed { arguments } else { 0 });
        let entry = Va::new(0x7000_0000);
        let request = raise_exception(Guest::sole(&mut program.memory), entry, (ExceptionCode(code), Flags(flags), Number(count), given)).map_err(halted)?;
        let params = if pointed { count.min(15) } else { 0 };
        let mut info = [0; 15];
        for (slot, word) in info.iter_mut().zip(words).take(usize::try_from(params).unwrap_or_default()) {
            *slot = word;
        }
        let site = program.record_of(request)?;
        prop_assert!(site.address > entry.get());
        prop_assert_eq!(site, ExceptionRecord { code, flags: flags & EXCEPTION_NONCONTINUABLE, record: 0, address: site.address, params, info });

        let raised = program.record_of(raise_status(Va::new(AT), ExceptionCode(code)))?;
        prop_assert_eq!(raised, ExceptionRecord::plain(code, EXCEPTION_NONCONTINUABLE, 0, AT));

        let failed = program.record_of(report_failure(Va::new(AT), (ExceptionCode(code), Va::new(byte))))?;
        prop_assert_eq!((failed.params, failed.info.first().copied()), (1, Some(byte)));
        prop_assert_eq!(program.calls.len(), 1);
    }

    /// 文字列の例外は、UTF-16 の記録、ANSI の記録の順にベクタ化されたハンドラだけに見せ、置いたブロックを放して、
    /// 起こした所から戻る。続けると答えれば残りを見せない。
    #[test]
    fn a_printed_text_returns_to_its_caller(text in "[a-z]{0,8}", wide: bool, taken: bool) {
        let mut program = Program::new(&[HANDLERS], &[]).map_err(halted)?;
        program.vectored(&[VECTORED]);
        program.answers.insert(VECTORED, if taken { CONTINUE } else { 0 });
        let held = ESP.saturating_add(0x100);
        Guest::sole(&mut program.memory).write(Va::new(held), text.as_bytes()).map_err(halted)?;
        let count = u32::try_from(text.len()).unwrap_or_default().saturating_add(1);
        let (ansi, unicode) = (Text { at: held, count }, Text { at: 0x1234, count });
        let printed = Printed { wide: wide.then_some(unicode), ansi, held: wide.then_some(held), address: AT };
        let outcome = asked(&mut program, Request::Print(printed)).map_err(halted)?;
        prop_assert_eq!(outcome, Outcome::Run);
        prop_assert_eq!((program.cpu.eip, program.cpu.reg(Reg::Esp)), (BACK.ret, BACK.esp));
        prop_assert_eq!(program.released.last().copied(), Some(if wide { held } else { 0 }));
        let seen: Vec<_> = program.calls.iter().map(|call| (call.handler, call.record.code, call.record.params)).collect();
        let (first, second) = ((VECTORED, 0x4001_000A, 4), (VECTORED, 0x4001_0006, 2));
        let want = match (wide, taken) {
            (true, false) => vec![first, second],
            (true, true) => vec![first],
            (false, _) => vec![second],
        };
        prop_assert_eq!(seen, want);
    }
}

impl Program {
    /// 求め `request` を配り、ベクタ化されたハンドラが見た記録。呼び出しの記録は新しくする。
    fn record_of(&mut self, request: Request) -> Result<ExceptionRecord, TestCaseError> {
        self.calls.clear();
        self.cpu.set_reg(Reg::Esp, ESP);
        asked(self, request).map_err(halted)?;
        self.calls.first().map(|call| call.record).ok_or(TestCaseError::fail("ベクタ化されたハンドラが呼ばれない"))
    }
}

/// 続けられない例外を続けようとしたハンドラには、元の記録を指す STATUS_NONCONTINUABLE_EXCEPTION が上がる。
#[test]
fn a_noncontinuable_exception_cannot_continue() -> Result<(), Halt> {
    let mut program = Program::new(&[HANDLERS], &[])?;
    program.answers.insert(HANDLERS, 0);
    let outcome = requested(&mut program, BACK, raise_status(Va::new(AT), ExceptionCode(CODE)))?;
    assert_eq!(outcome, Outcome::Run);
    // ハンドラは一つ目に続けると答え、二つ目からは探し続ける。
    let first = program.step()?;
    assert_eq!(first, Outcome::Run);
    program.answers.insert(HANDLERS, 1);
    let ended = program.run(first)?;
    assert!(matches!(ended, Outcome::End(exception) if exception.code == STATUS_NONCONTINUABLE_EXCEPTION));
    let [Call { record: original, .. }, Call { record: nested, .. }, ..] = program.calls.as_slice() else { panic!("ハンドラが二度呼ばれない") };
    assert_eq!((original.code, nested.code, nested.address), (CODE, STATUS_NONCONTINUABLE_EXCEPTION, AT));
    assert_ne!(nested.record, 0);
    Ok(())
}
