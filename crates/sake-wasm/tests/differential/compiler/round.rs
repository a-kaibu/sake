//! 条件分岐の行き先と、連結先へ渡す実行量。

use sake_cpu::Reg;
use sake_wasm::abi::{self, Code};
use sake_wasm::compiler::Compiler;
use super::{CODE, Raw, Wasmi, each_like_the_reference, program};

/// dec ecx; jnz 先頭 を三周で抜ける。実行量がちょうど尽きれば残り 0 で連結し、
/// 次の周の途中までしか無ければその周に入らず Short で返す。
#[test]
fn the_last_round_counts_toward_the_budget_before_chaining() {
    for compact in [false, true] {
        for (budget, used, reason) in [
            (1u64, 0u64, Code::Short),
            (2, 2, Code::Next),
            (3, 2, Code::Short),
            (4, 4, Code::Next),
            (5, 4, Code::Short),
            (6, 6, Code::Next),
            (7, 6, Code::Next),
            (u64::MAX, 6, Code::Next),
        ] {
            let mut raw = Raw::new(&[0x49, 0x75, 0xFD], compact);
            let ecx = abi::REGS + 4;
            raw.set(ecx, &3u32.to_le_bytes());
            raw.set(abi::OPTIMIZED_STEPS, &42u64.to_le_bytes());
            assert_eq!(raw.call(budget.cast_signed()), reason.number(), "実行量 {budget}");
            let snapshot = raw.snapshot();
            let word = |offset| &snapshot[usize::try_from(offset).unwrap()..][..4];
            let next = if used == 6 { CODE + 3 } else { CODE };
            assert_eq!(word(ecx), &(3 - u32::try_from(used / 2).unwrap()).to_le_bytes());
            assert_eq!(word(abi::EIP), &next.to_le_bytes());
            let counter = usize::try_from(abi::OPTIMIZED_STEPS).unwrap();
            assert_eq!(&snapshot[counter..][..8], &(42 + used).to_le_bytes());
            let chain = (reason == Code::Next).then_some(((budget - used).cast_signed(), next.cast_signed()));
            assert_eq!(*raw.store.data(), (0, chain));
        }
    }
}

/// TEST の結果を分岐にだけ使うときは、非零判定を select に任せる。
/// 下位ビットだけが 0 の入力と値全体が 0 の入力を、参照実行器と比べる。
#[test]
fn a_zero_branch_selects_on_the_tested_word() {
    use wasmparser::{Operator, Parser, Payload};
    let mut engine = Wasmi::new().unwrap();
    for jump in [0x74, 0x75] { // test eax,eax; jz/jnz +16
        let bytes = [0x85, 0xC0, jump, 0x10];
        let compiler = Compiler::default();
        let block = compiler.compile(CODE, &bytes, None).unwrap().block;
        for payload in Parser::new(0).parse_all(&block.wasm) {
            let Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
            for op in body.get_operators_reader().unwrap() {
                assert!(!matches!(op.unwrap(), Operator::I32Eqz | Operator::I32Xor));
            }
        }
        let (ram, mut cpu) = program(&bytes);
        let cpus = [0, 1, 2, 0x8000_0000, u32::MAX].map(|word| {
            cpu.set_reg(Reg::Eax, word);
            cpu
        });
        each_like_the_reference(&mut engine, compiler, &bytes, &ram, None, cpus, "test eax,eax");
    }
}

/// 一周の終わりの出口を実行量不足にも使う版と、次の周の入口に別の出口を置く版を
/// 呼び比べる。レジスタと EIP のほか、遅延フラグ・読出しの失敗・連結先の実行量も照合する。
#[test]
fn sharing_the_loop_exit_preserves_state_at_every_budget() {
    for bytes in [
        &[0x40, 0xEB, 0xFD][..], // inc eax; jmp
        &[0x49, 0x74, 0xFD], // dec ecx; jz
        &[0x39, 0xC8, 0x72, 0xFC], // cmp eax,ecx; jb
        &[0x49, 0xFF, 0xE0], // dec ecx; jmp eax
        &[0x91, 0x49, 0x75, 0xFC], // xchg eax,ecx; dec ecx; jnz
        &[0x40, 0x8B, 0x03, 0xEB, 0xFB], // inc eax; mov eax,[ebx]; jmp
        &[0x11, 0xC8, 0x75, 0xFC], // adc eax,ecx; jnz (次の周で CF を使う)
        &[0x83, 0xE9, 1, 0x77, 0xFB], // sub ecx,1; ja
    ] {
        let mut separate = Raw::new(bytes, false);
        let mut shared = Raw::new(bytes, true);
        for (eax, ecx) in [(0, 1u32), (CODE, 2), (1, 3), (u32::MAX, 0)] {
            for budget in 0..=12 {
                let run = |raw: &mut Raw| {
                    *raw.store.data_mut() = (0, None);
                    raw.set(0, &[0; abi::STATE_LEN]);
                    raw.set(abi::REGS, &eax.to_le_bytes());
                    raw.set(abi::REGS + 4, &ecx.to_le_bytes());
                    raw.set(abi::FLAGS, &1u32.to_le_bytes());
                    raw.set(abi::OPTIMIZED_STEPS, &42u64.to_le_bytes());
                    (raw.call(budget), raw.snapshot(), *raw.store.data())
                };
                assert_eq!(run(&mut shared), run(&mut separate), "{bytes:02x?} {eax} {ecx} {budget}");
            }
        }
    }
}
