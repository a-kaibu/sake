//! ゲストが境界の登録のハンドラを直接呼んだ所と、呼び返しの例外を受け止める登録。

use proptest::prelude::*;
use sake_cpu::Reg;
use sake_winapi::error::WinError;
use sake_winapi::exception::{Detail, Exception, Touch, Violation, violation};
use sake_winapi::step::Halt;

use super::program::{CHAIN, ESP, FILTER, GATES, GUARD, HANDLERS, Program};
use crate::exception::answers::Nested;
use crate::exception::bottom::bottom_called;
use crate::exception::dispatch::raise;
use crate::exception::guard::{guard_called, leave};
use crate::exception::record::{EXCEPTION_UNWIND, EXCEPTION_UNWINDING};
use crate::exception::returned::nested_called;
use crate::exception::thread::{Back, Outcome};

/// 戻り先の番地。
const RET: u32 = 0x30_7777;
/// 受け止められる例外の番号 (STATUS_INTEGER_DIVIDE_BY_ZERO)。
const STATUS_INTEGER_DIVIDE_BY_ZERO: u32 = 0xC000_0094;
/// 呼び返しを呼んだ関数の戻る所。
const BACK: Back = Back { ret: RET, esp: 0x1_3F00 };

/// 渡す記録、登録、配送の文脈の番地。
const RECORD: u32 = ESP + 0x40;
const FRAME: u32 = ESP + 0xA0;
const DISPATCHER: u32 = ESP + 0xC0;

/// 模型の失敗を試験の失敗にする。
pub(super) fn halted(halt: Halt) -> TestCaseError {
    TestCaseError::fail(format!("{halt:?}"))
}

/// 戻り先 `ret` で、フラグ `flags` の記録を渡してハンドラを直接呼んだところ。
fn asked(ret: u32, flags: u32) -> Result<Program, TestCaseError> {
    let mut program = Program::new(&[], &[]).map_err(halted)?;
    program.write(ESP, &[ret, RECORD, FRAME, 0, DISPATCHER]).map_err(halted)?;
    program.write(RECORD, &[STATUS_INTEGER_DIVIDE_BY_ZERO, flags]).map_err(halted)?;
    Ok(program)
}

/// 番地 `addr` を読めないアクセス違反。
fn unreadable(addr: u32) -> Outcome {
    Outcome::Raise(violation(GATES.exception, Violation { addr, access: Touch::Read }))
}

proptest! {
    /// 直接呼んだ入れ子の登録のハンドラは、記録のフラグと種類で決まる答えを EAX に、登録の三つ目の語を配送の文脈に
    /// 書いて戻る。引数を読めなければアクセス違反。
    #[test]
    fn a_called_nested_handler_answers(ret: u32, establisher: u32, missing in 1u32..0x1_0000, noise: u32) {
        let noise = noise & !EXCEPTION_UNWIND;
        for (nested, flags, answer, written) in [
            (Nested::Exception, noise, 2, establisher),
            (Nested::Exception, noise | EXCEPTION_UNWINDING, 1, 0),
            (Nested::Unwind, noise, 1, 0),
            (Nested::Unwind, noise | EXCEPTION_UNWINDING, 3, establisher),
        ] {
            let mut program = asked(ret, flags)?;
            program.write(FRAME, &[0, 0, establisher]).map_err(halted)?;
            prop_assert_eq!(nested_called(&mut program, GATES.exception, nested), Ok(Outcome::Run));
            prop_assert_eq!((program.cpu.eip, program.cpu.reg(Reg::Esp), program.cpu.reg(Reg::Eax)), (ret, ESP + 4, answer));
            prop_assert_eq!(program.words(DISPATCHER), Ok([written]));

            program.cpu.set_reg(Reg::Esp, ESP);
            program.write(ESP, &[ret, missing]).map_err(halted)?;
            prop_assert_eq!(nested_called(&mut program, GATES.exception, nested), Ok(unreadable(missing)));
            program.cpu.set_reg(Reg::Esp, missing);
            prop_assert_eq!(nested_called(&mut program, GATES.exception, nested), Ok(unreadable(missing)));
        }
    }

    /// 直接呼んだ呼び返しの登録のハンドラは、探し続ける答えで戻る。戻り先を読めなければアクセス違反。
    #[test]
    fn a_called_guard_keeps_searching(ret: u32, missing in 1u32..0x1_0000) {
        let mut program = asked(ret, 0)?;
        prop_assert_eq!(guard_called(&mut program, GATES.exception), Ok(Outcome::Run));
        prop_assert_eq!((program.cpu.eip, program.cpu.reg(Reg::Esp), program.cpu.reg(Reg::Eax)), (ret, ESP + 4, 1));
        program.cpu.set_reg(Reg::Esp, missing);
        prop_assert_eq!(guard_called(&mut program, GATES.exception), Ok(unreadable(missing)));
    }

    /// 直接呼んだ底のハンドラは、巻き戻しには探し続ける答えで戻り、例外なら未処理の例外の関数へ記録を見せて、
    /// 続ける答え (負) なら ExceptionContinueExecution で戻る。他の答えか関数が無ければ例外の番号で終える。
    #[test]
    fn a_called_bottom_asks_the_filter(ret in 1u32..0x1_0000, answer in prop::option::of(any::<u32>()), unwinding: bool, missing in 1u32..0x1_0000) {
        let mut program = asked(ret, if unwinding { EXCEPTION_UNWINDING } else { 0 })?;
        let bottom = program.chain().map_err(halted)?.last().copied().unwrap_or_default();
        program.write(ESP + 8, &[bottom]).map_err(halted)?;
        program.filter = answer.map(|_| FILTER);
        program.answers.insert(FILTER, answer.unwrap_or_default());
        let outcome = bottom_called(&mut program, GATES.exception).and_then(|outcome| program.run(outcome)).map_err(halted)?;
        let continues = answer.is_some_and(|answer| answer > i32::MAX.unsigned_abs());
        if unwinding || continues {
            prop_assert_eq!(outcome, Outcome::Run);
            prop_assert_eq!((program.cpu.eip, program.cpu.reg(Reg::Esp), program.cpu.reg(Reg::Eax)), (ret, ESP + 4, u32::from(unwinding)));
        } else {
            prop_assert!(matches!(outcome, Outcome::End(ended) if ended.code == STATUS_INTEGER_DIVIDE_BY_ZERO));
        }
        prop_assert_eq!(program.calls.len(), usize::from(!unwinding && answer.is_some()));

        program.cpu.set_reg(Reg::Esp, missing);
        prop_assert_eq!(bottom_called(&mut program, GATES.exception), Ok(unreadable(missing)));
    }
}

/// 普通に戻った呼び返しの登録は連なりから外れ、読めない登録なら連なりは終わる。
#[test]
fn a_guard_is_unlinked() -> Result<(), Halt> {
    let mut program = Program::new(&[GUARD, HANDLERS], &[])?;
    let chain = program.chain()?;
    leave(&mut program, CHAIN)?;
    assert_eq!(program.chain()?.as_slice(), chain.get(1..).unwrap_or_default());
    leave(&mut program, 0x100)?;
    assert_eq!(program.chain()?, []);
    Ok(())
}

proptest! {
    /// 呼び返しの登録に着いた例外は、内側のハンドラを例外の記録、次に巻き戻しの印を立てた同じ記録で呼び、呼び返しを
    /// 捨てて、関数を例外の番号のエラーで戻す。外側のハンドラは呼ばれない。
    #[test]
    fn a_guard_catches_what_its_inner_handlers_pass(inner in 0u32..4, outer in 0u32..3) {
        let handlers: Vec<u32> = (0..inner).map(|index| HANDLERS.saturating_add(index)).collect();
        let outside = (0..outer).map(|index| HANDLERS.saturating_add(100).saturating_add(index));
        let all: Vec<u32> = handlers.iter().copied().chain([GUARD]).chain(outside).collect();
        let exception = Exception { code: STATUS_INTEGER_DIVIDE_BY_ZERO, eip: RET, detail: Detail::Plain };
        let caught = || {
            let mut program = Program::new(&all, &[])?;
            let chain = program.chain()?;
            let place = handlers.len();
            let guard = chain.get(place).copied().unwrap_or_default();
            program.guarded = vec![(guard.saturating_add(0x100), Back { ret: 0, esp: 0 }), (guard, BACK), (CHAIN.saturating_sub(0x100), Back { ret: 1, esp: 1 })];
            let outcome = raise(&mut program, exception)?;
            let outcome = program.run(outcome)?;
            let left = program.chain()?;
            Ok::<_, Halt>((program, outcome, left == chain.get(place.saturating_add(1)..).unwrap_or_default()))
        };
        let (program, outcome, unlinked) = caught().map_err(halted)?;
        prop_assert_eq!(outcome, Outcome::Fail { back: BACK, error: WinError::INTEGER_DIVIDE });
        prop_assert!(unlinked);
        prop_assert_eq!(program.guarded.len(), 1);
        let pass = |flags| handlers.iter().map(move |handler| (*handler, STATUS_INTEGER_DIVIDE_BY_ZERO, flags));
        prop_assert_eq!(program.seen(), pass(0).chain(pass(EXCEPTION_UNWINDING)).collect::<Vec<_>>());
    }
}
