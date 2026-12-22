//! 持ち上げない命令の台帳 (docs/ssa-ops.toml): どの種類の命令でも、ブロックはその前で終わり、
//! 終わったブロックは参照実行器と同じに動く。`support` の答えは持ち上げの実際と一致する。

use sake_cpu::exec::BlockLimit;
use sake_cpu::decode::decode;
use sake_cpu::{Cpu, Reg};
use sake_harness::{Code, DATA, Rng, instruction_bytes, mmx_program, sse_program, x87_program};
use sake_ssa::ir::Stop;
use sake_ssa::lift::{Extent, Reach, lift};
use sake_ssa::support::{Support, Unlifted, support};

use super::harness::{CODE, Case, Ram, compare};

/// 種類 `kind` の命令の一つ。
fn example(kind: Unlifted) -> &'static [u8] {
    match kind {
        // ROL EAX, 1
        Unlifted::Rotate => &[0xD1, 0xC0],
        // SHLD EAX, ECX, 1
        Unlifted::DoubleShift => &[0x0F, 0xA4, 0xC8, 0x01],
        // BT EAX, ECX
        Unlifted::Bit => &[0x0F, 0xA3, 0xC8],
        // PUSHAD
        Unlifted::PushPopAll => &[0x60],
        // PUSHFD
        Unlifted::PushPopFlags => &[0x9C],
        // LODSB
        Unlifted::Str => &[0xAC],
        // INT3
        Unlifted::Trap => &[0xCC],
        // FNINIT
        Unlifted::X87 => &[0xDB, 0xE3],
        // RCPPS XMM0, XMM1
        Unlifted::Sse => &[0x0F, 0x53, 0xC1],
        // MASKMOVQ MM0, MM1
        Unlifted::Mmx => &[0x0F, 0xF7, 0xC1],
        // CPUID
        Unlifted::Cpuid => &[0x0F, 0xA2],
        // CMPXCHG8B [ESI]
        Unlifted::CmpxchgPair => &[0x0F, 0xC7, 0x0E],
        Unlifted::Rdtsc => &[0x0F, 0x31],
        // MOV EAX, GS
        Unlifted::Segment => &[0x8C, 0xE8],
    }
}

/// 持ち上げた SSE・SSE2 の形 (`sse_program` の全ての形) は、持ち上がったままである。一つでも外れると、その命令の
/// 度に翻訳したコードを出て参照実行器で実行する (e155 の体験版で 190 万回あった)。
#[test]
fn every_generated_sse_instruction_is_lifted() {
    let mut rng = Rng::new(0x55E);
    for _ in 0..20_000 {
        let bytes = sse_program(&mut rng, 1);
        let inst = decode(&bytes, CODE).unwrap();
        assert_eq!(support(inst.op), Support::Body, "{bytes:02X?}: {:?}", inst.op);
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
        let block = lift(&mut ram.clone(), CODE, None, BlockLimit::MAX);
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
        let block = lift(&mut Code { base: CODE, bytes: &bytes }, CODE, None, BlockLimit::MAX);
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

/// 無作為な命令の列 (整数・SSE・x87・x87 と MMX の混ぜ物) で、命令の種類だけから決めた区切り ([`Extent`]) は、持ち上げた
/// ブロックの命令の数と終わった理由に等しい。どの理由も現れる。
#[test]
fn the_extent_ends_where_the_lifter_does() {
    let mut rng = Rng::new(0xE07E);
    let (mut branch, mut unlifted, mut shared, mut long) = (0usize, 0usize, 0usize, 0usize);
    for round in 0..8_000u32 {
        let mut bytes = Vec::new();
        for _ in 0..8 {
            match rng.below(5) {
                0 | 1 => {
                    let mut one = instruction_bytes(&mut rng, &[0x66, 0xF2, 0xF3], 3);
                    let Ok(inst) = decode(&one, CODE) else { continue };
                    one.truncate(usize::from(inst.len));
                    bytes.extend(one);
                }
                2 => bytes.extend(sse_program(&mut rng, 2)),
                3 => bytes.extend(x87_program(&mut rng, 1)),
                _ => bytes.extend(mmx_program(&mut rng, 1)),
            }
        }
        let block = lift(&mut Code { base: CODE, bytes: &bytes }, CODE, None, BlockLimit::MAX);
        let mut extent = Extent::default();
        let (mut at, mut taken) = (0usize, 0usize);
        let stop = loop {
            let eip = CODE.wrapping_add(u32::try_from(at).unwrap());
            let Ok(inst) = decode(&bytes[at..], eip) else { break Stop::Undecodable };
            let reach = extent.take(inst.op);
            if let Reach::Before(stop) = reach {
                break stop;
            }
            at = at.wrapping_add(usize::from(inst.len));
            taken = taken.wrapping_add(1);
            if reach == Reach::Last {
                break Stop::Branch;
            }
        };
        assert_eq!((block.steps.len(), block.stop), (taken, stop), "{round}: {bytes:02X?}");
        match stop {
            Stop::Branch => branch = branch.wrapping_add(1),
            Stop::Unlifted => unlifted = unlifted.wrapping_add(1),
            Stop::Shared => shared = shared.wrapping_add(1),
            Stop::Undecodable | Stop::Limit | Stop::Gate => {}
        }
        long = long.wrapping_add(usize::from(taken > 4));
    }
    assert!(branch > 200 && unlifted > 200 && shared > 200 && long > 500, "分岐 {branch}、持ち上げない {unlifted}、逆の組 {shared}、長い {long} (偏っている)");
}
