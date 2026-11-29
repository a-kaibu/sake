//! 持ち上げない命令の台帳 (docs/ssa-ops.toml): どの種類の命令でも、ブロックはその前で終わり、
//! 終わったブロックは参照実行器と同じに動く。`support` の答えは持ち上げの実際と一致する。

use sake_cpu::decode::decode;
use sake_cpu::{Cpu, Reg};
use sake_harness::{Code, DATA, Rng, instruction_bytes};
use sake_ssa::ir::Stop;
use sake_ssa::lift::lift;
use sake_ssa::support::{Support, Unlifted, support};

use super::harness::{CODE, Case, Ram, compare};

/// 種類 `kind` の命令の一つ。
fn example(kind: Unlifted) -> &'static [u8] {
    match kind {
        // ROL EAX, 1
        Unlifted::Rotate => &[0xD1, 0xC0],
        // MUL ECX
        Unlifted::MulDiv => &[0xF7, 0xE1],
        // IMUL EAX, ECX
        Unlifted::Imul => &[0x0F, 0xAF, 0xC1],
        // SHLD EAX, ECX, 1
        Unlifted::DoubleShift => &[0x0F, 0xA4, 0xC8, 0x01],
        // BT EAX, ECX
        Unlifted::Bit => &[0x0F, 0xA3, 0xC8],
        // BSF EAX, ECX
        Unlifted::BitScan => &[0x0F, 0xBC, 0xC1],
        // XADD EAX, ECX
        Unlifted::Xadd => &[0x0F, 0xC1, 0xC8],
        // CMPXCHG EAX, ECX
        Unlifted::Cmpxchg => &[0x0F, 0xB1, 0xC8],
        // PUSHAD
        Unlifted::PushPopAll => &[0x60],
        // PUSHFD
        Unlifted::PushPopFlags => &[0x9C],
        // LODSB
        Unlifted::Str => &[0xAC],
        // INT3
        Unlifted::Trap => &[0xCC],
        // FLD1
        Unlifted::X87 => &[0xD9, 0xE8],
        // CPUID
        Unlifted::Cpuid => &[0x0F, 0xA2],
    }
}

/// どの種類でも: その命令は `support` で持ち上げない種類になり、INC EAX の後に置くとブロックは
/// INC EAX だけで、その命令の前で終わり、参照実行器と同じに動く。
#[test]
fn every_unlifted_kind_ends_the_block_before_it() {
    for kind in Unlifted::ALL {
        let bytes = example(kind);
        let inst = decode(bytes, CODE.wrapping_add(1)).unwrap();
        assert_eq!(usize::from(inst.len), bytes.len(), "{kind:?}");
        assert_eq!(support(inst.op), Support::Stops(kind), "{kind:?}: {:?}", inst.op);
        let mut ram = Ram::new(false);
        ram.code_mut().fill(0xF4);
        ram.bytes[0] = 0x40;
        ram.bytes[1..=bytes.len()].copy_from_slice(bytes);
        let mut cpu = Cpu::new(CODE);
        cpu.set_reg(Reg::Esp, DATA.wrapping_add(0x1000));
        cpu.set_reg(Reg::Esi, DATA);
        let block = lift(&mut ram.clone(), CODE, None);
        assert_eq!((block.steps.len(), block.stop, block.end), (1, Stop::Unlifted, CODE.wrapping_add(1)), "{kind:?}");
        compare(&block, &Case { ram, cpu }).unwrap();
    }
}

/// 無作為な命令の一つを、その命令だけを読めるメモリで持ち上げると、`support` が持ち上げると
/// 答えた命令だけが一つの命令のブロックになる。どの扱い (と、どの持ち上げない種類) も現れる。
#[test]
fn support_matches_what_the_lifter_does() {
    let mut rng = Rng::new(0x55AA);
    let mut seen = std::collections::BTreeSet::new();
    let (mut body, mut branch) = (0usize, 0usize);
    for _ in 0..40_000 {
        let mut bytes = instruction_bytes(&mut rng, &[0x66, 0xF2, 0xF3, 0x2E, 0x3E], 3);
        let Ok(inst) = decode(&bytes, CODE) else { continue };
        bytes.truncate(usize::from(inst.len));
        let block = lift(&mut Code { base: CODE, bytes: &bytes }, CODE, None);
        let lifted = block.steps.len() == 1;
        match support(inst.op) {
            Support::Body => body = body.wrapping_add(usize::from(lifted)),
            Support::Branch => branch = branch.wrapping_add(usize::from(lifted)),
            Support::Stops(kind) => {
                seen.insert(kind);
            }
        }
        assert_eq!(lifted, !matches!(support(inst.op), Support::Stops(_)), "{:?} {bytes:02X?}", inst.op);
        if !lifted {
            assert_eq!(block.stop, Stop::Unlifted, "{:?}", inst.op);
        }
    }
    assert!(body > 0 && branch > 0, "{body} {branch}");
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), Unlifted::ALL.to_vec());
}
