//! 配送の部品の試験: 記録と配送の状態のバイトの形、ハンドラと未処理の例外の関数の答えの扱い、登録の
//! 範囲、CONTEXT の読み書き。Windows の RtlDispatchException・RtlUnwind・RtlpExceptionHandler・
//! RtlpUnwindHandler の扱いを、実装とは別に表に書いて比べる。

use proptest::prelude::*;
use sake_cpu::{Cpu, Flags, Reg};

use super::answers::{Disposition, Nested, Next, Verdict, after_exception, after_unwind, verdict};
use super::block::{Block, Kind, Stage};
use super::context::{EXTENDED, decode, encode};
use super::guard::guard_at;
use super::record::{EXCEPTION_EXIT_UNWIND, EXCEPTION_NESTED_CALL, EXCEPTION_NONCONTINUABLE, EXCEPTION_STACK_INVALID, EXCEPTION_UNWIND, EXCEPTION_UNWINDING, ExceptionRecord, STATUS_INVALID_DISPOSITION, STATUS_NONCONTINUABLE_EXCEPTION};
use super::thread::Stack;

mod called;
mod delivery;
mod program;

/// 全ての答え。
const DISPOSITIONS: [Disposition; 5] = [Disposition::ContinueExecution, Disposition::ContinueSearch, Disposition::Nested, Disposition::Collided, Disposition::Invalid];
/// 全ての種類と段。
const KINDS: [Kind; 8] = [Kind::Exception, Kind::Unwind, Kind::Final, Kind::Called, Kind::WideText, Kind::AnsiText, Kind::Fatal, Kind::Guard];
const STAGES: [Stage; 4] = [Stage::Handler, Stage::Filter, Stage::Vectored, Stage::Continuing];

prop_compose! {
    fn any_record()(code: u32, flags: u32, record: u32, address: u32, params: u32, info: [u32; 15]) -> ExceptionRecord {
        ExceptionRecord { code, flags, record, address, params, info }
    }
}

prop_compose! {
    fn any_block()(kind in 0usize..6, stage in 0usize..4, words: [u32; 12], call: [u32; 7]) -> Block {
        let [record, context, current, nested, dispatcher, target, first, second, next, handler, establisher, origin] = words;
        Block {
            kind: KINDS.get(kind).copied().unwrap_or(Kind::Exception),
            stage: STAGES.get(stage).copied().unwrap_or(Stage::Handler),
            record, context, current, nested, dispatcher, target,
            pointers: [first, second],
            frame: [next, handler, establisher],
            origin,
            call,
        }
    }
}

proptest! {
    /// 記録と配送の状態は、バイトの形から元に戻る。配送の状態は置いた所の印を持ち、別の所では読めない。
    #[test]
    fn a_record_and_a_block_round_trip_through_their_bytes(record in any_record(), block in any_block(), at: u32, other: u32) {
        prop_assert_eq!(ExceptionRecord::from_bytes(&record.bytes()), record);
        prop_assert_eq!(Block::from_bytes(&block.bytes(at), at), Some(block));
        prop_assume!(other != at);
        prop_assert_eq!(Block::from_bytes(&block.bytes(at), other), None);
    }

    /// 登録はスタックの中の 4 バイトの境にあり、語が全て収まる。
    #[test]
    fn a_registration_lies_inside_the_stack(limit: u32, size in 0u32..64, offset in 0u32..80, words in 1u32..4) {
        let (base, at) = (limit.saturating_add(size), limit.saturating_add(offset));
        let inside = at % 4 == 0 && u64::from(at).saturating_add(u64::from(words).saturating_mul(4)) <= u64::from(base);
        prop_assert_eq!(Stack { base, limit }.holds(at, words), inside);
        let above = Stack { base, limit: at.saturating_add(1) };
        prop_assert!(!above.holds(at, words));
    }

    /// 呼び返しの登録は、呼び出しの ESP のすぐ下の 4 バイトの境に収まる。
    #[test]
    fn a_guard_sits_below_the_stack_pointer(esp in 16u32..) {
        let reg = guard_at(esp);
        prop_assert_eq!(reg % 4, 0);
        let gap = reg.checked_add(8).and_then(|end| esp.checked_sub(end));
        prop_assert!(gap.is_some_and(|gap| gap < 4));
    }

    /// 未処理の例外の関数の答えは、負なら続け、他は底まで巻き戻す。ハンドラの答えは Windows の表の通りに進む。
    #[test]
    fn each_disposition_leads_where_windows_goes(reg: u32, base: u32, value: u32) {
        let continues = i32::from_le_bytes(value.to_le_bytes()) < 0;
        prop_assert_eq!(verdict(value), if continues { Verdict::Continue } else { Verdict::Final });
        for disposition in DISPOSITIONS {
            for flags in [0, EXCEPTION_NONCONTINUABLE, EXCEPTION_STACK_INVALID, EXCEPTION_NESTED_CALL, EXCEPTION_NONCONTINUABLE | EXCEPTION_STACK_INVALID] {
                for (nested, dispatcher) in [(0, 0), (reg, 0), (0, base), (reg, base)] {
                    check_exception(disposition, flags, nested, dispatcher, reg, base)?;
                }
            }
            let unwound = match disposition {
                Disposition::ContinueSearch => Ok(reg),
                Disposition::Collided => Ok(base),
                Disposition::ContinueExecution | Disposition::Nested | Disposition::Invalid => Err(STATUS_INVALID_DISPOSITION),
            };
            prop_assert_eq!(after_unwind(disposition, reg, base), unwound);
        }
        for flags in [0, EXCEPTION_UNWINDING, EXCEPTION_EXIT_UNWIND, EXCEPTION_UNWIND] {
            let unwinding = flags != 0;
            let exception = if unwinding { (Disposition::ContinueSearch, None) } else { (Disposition::Nested, Some(reg)) };
            let unwind = if unwinding { (Disposition::Collided, Some(reg)) } else { (Disposition::ContinueSearch, None) };
            prop_assert_eq!(Nested::Exception.answer(flags, reg), exception);
            prop_assert_eq!(Nested::Unwind.answer(flags, reg), unwind);
        }
    }

    /// CONTEXT は汎用レジスタ・EIP・EFLAGS (ゲストが書けるビットに割り込みの許しを立てて)・XMM・MXCSR を読み戻し、
    /// FloatSave の語の欄の上位 16 ビットは 0。拡張の部分があれば FloatSave は読まない。拡張の部分の MXCSR に
    /// 予約のビットがあれば、拡張の部分を読まずに拒む (制御と整数の部分は読む)。
    #[test]
    fn a_context_round_trips_the_thread_state(regs: [u32; 8], eip: u32, flags: u32, status: u16, xmm: [u128; 8], mxcsr in prop_oneof![0u32..0x1_0000, any::<u32>()]) {
        let mut cpu = Cpu::new(0);
        for (at, value) in (0u8..8).zip(regs) {
            cpu.set_reg(Reg::from_bits(at), value);
        }
        for (at, value) in (0u8..8).zip(xmm) {
            cpu.sse.set_xmm(at, value);
        }
        cpu.flags = Flags::from_bits(flags);
        let mut bytes = encode(&cpu, eip);
        for at in [0x1Cusize, 0x20, 0x24, 0x34] {
            prop_assert_eq!(bytes.get(at.wrapping_add(2)..at.wrapping_add(4)), Some([0u8, 0].as_slice()));
        }
        if let Some(slot) = bytes.get_mut(0x20..0x22) {
            slot.copy_from_slice(&status.to_le_bytes());
        }
        if let Some(slot) = bytes.get_mut(EXTENDED + 24..EXTENDED + 28) {
            slot.copy_from_slice(&mxcsr.to_le_bytes());
        }
        let mut back = Cpu::new(0);
        let read = decode(&mut back, &bytes);
        prop_assert_eq!(read.is_some(), mxcsr >> 16 == 0);
        if read.is_some() {
            prop_assert_eq!(back.sse.mxcsr(), mxcsr);
            prop_assert_eq!(back.sse.xmm, cpu.sse.xmm);
        } else {
            prop_assert_eq!(back.sse, Cpu::new(0).sse);
        }
        for at in 0u8..8 {
            prop_assert_eq!(back.reg(Reg::from_bits(at)), cpu.reg(Reg::from_bits(at)));
        }
        prop_assert_eq!(back.eip, eip);
        prop_assert_eq!(back.flags, Flags::from_bits(flags & 0x003F_4DD7 | 0x200));
        prop_assert_eq!(back.fpu, cpu.fpu);
    }
}

/// 例外のハンドラの答えの扱いを、Windows の RtlDispatchException の表と比べる。
fn check_exception(disposition: Disposition, flags: u32, nested: u32, dispatcher: u32, current: u32, next: u32) -> Result<(), TestCaseError> {
    let mut block = Block::new(Kind::Exception, 0, 0, 0);
    (block.current, block.nested, block.dispatcher) = (current, nested, dispatcher);
    let mut record = ExceptionRecord::plain(1, flags, 0, 0);
    let got = after_exception(&mut block, &mut record, disposition, next);
    // 答えた登録が入れ子の一番外なら、入れ子の印と一番外の登録を消してから扱う。
    let (mut flags, mut nested) = (flags, nested);
    if nested == current {
        flags &= !EXCEPTION_NESTED_CALL;
        nested = 0;
    }
    let want = match disposition {
        Disposition::ContinueExecution if flags & EXCEPTION_NONCONTINUABLE != 0 => Next::Raise(STATUS_NONCONTINUABLE_EXCEPTION),
        Disposition::ContinueExecution => Next::Continue,
        Disposition::ContinueSearch if flags & EXCEPTION_STACK_INVALID != 0 => Next::Unhandled,
        Disposition::ContinueSearch => Next::Search(next),
        Disposition::Nested => {
            flags |= EXCEPTION_NESTED_CALL;
            nested = nested.max(dispatcher);
            Next::Search(next)
        }
        Disposition::Collided | Disposition::Invalid => Next::Raise(STATUS_INVALID_DISPOSITION),
    };
    prop_assert_eq!(got, want);
    prop_assert_eq!(record.flags, flags);
    prop_assert_eq!(block.nested, nested);
    Ok(())
}
