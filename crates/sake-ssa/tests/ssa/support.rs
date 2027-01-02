//! 持ち上げない命令: どの種類の命令でも、ブロックはその前で終わり、
//! 終わったブロックは参照実行器と同じに動く。`support` の答えは持ち上げの実際と一致する。

use sake_cpu::exec::{BlockLimit, Gate};
use sake_cpu::decode::decode;
use sake_cpu::inst::{Op, Target};
use sake_cpu::{Cpu, Reg};
use sake_harness::{Code, DATA, Rng, instruction_bytes, mmx_program, sse_program, x87_program};
use sake_ssa::ir::{Block, Node, Stop};
use sake_ssa::lift::{Extent, Reach, lift, outline};
use sake_ssa::support::{Support, Unlifted, support};

use super::harness::{CODE, Case, Ram, compare, some_limit};

/// 解読できる無作為な命令一つのバイト列 (解読できない列を引いたら空)。
fn decodable(rng: &mut Rng) -> Vec<u8> {
    let mut one = instruction_bytes(rng, &[0x66, 0xF2, 0xF3], 3);
    let len = decode(&one, CODE).map_or(0, |inst| usize::from(inst.len));
    one.truncate(len);
    one
}

/// 種類 `kind` の命令の一つ。
fn example(kind: Unlifted) -> &'static [u8] {
    match kind {
        // ROL EAX, 1
        Unlifted::Rotate => &[0xD1, 0xD0],
        // SHLD AX, CX, 1
        Unlifted::DoubleShift => &[0x66, 0x0F, 0xA4, 0xC8, 0x01],
        // BT EAX, ECX
        Unlifted::Bit => &[0x0F, 0xA3, 0xC8],
        // PUSHAD
        Unlifted::PushPopAll => &[0x60],
        // PUSHFD
        Unlifted::PushPopFlags => &[0x9C],
        // REP LODSB
        Unlifted::Str => &[0xF3, 0xAC],
        // INT3
        Unlifted::Trap => &[0xCC],
        // FNINIT
        Unlifted::X87 => &[0xDB, 0xE3],
        // RCPPS XMM0, XMM1
        Unlifted::Sse => &[0x0F, 0x53, 0xC1],
        // MASKMOVQ MM0, MM1
        Unlifted::Mmx => &[0x0F, 0xF7, 0xC1],
        // MOV EAX, GS
        Unlifted::Segment => &[0x8C, 0xE8],
        // CPUID
        Unlifted::Cpuid => &[0x0F, 0xA2],
        Unlifted::Rdtsc => &[0x0F, 0x31],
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
    let mut seen = sake_ordered::BTreeSet::new();
    let (mut body, mut branch) = (0usize, 0usize);
    for _ in 0..40_000 {
        match support_is_lifted(&mut rng) {
            Some(Support::Body) => body = body.wrapping_add(1),
            Some(Support::Branch) => branch = branch.wrapping_add(1),
            Some(Support::Stops(kind)) => {
                seen.insert(kind);
            }
            None => {}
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
    for _ in 0..8_000u32 {
        let (taken, stop) = extent_ends(&mut rng);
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

/// 持ち上げたブロックの行き先。
fn targets_of(block: &Block) -> Vec<u32> {
    let targets: [Option<u32>; 2] = block.steps.last().map_or([None; 2], |last| {
        let eip = last.after().eip;
        match block.node(eip) {
            Some(Node::Const(k)) => [Some(k), None],
            Some(Node::Select(_, a, b)) => match (block.constant(a), block.constant(b)) {
                (Some(a), Some(b)) => [Some(a), (a != b).then_some(b)],
                _ => [None; 2],
            },
            _ => [None; 2],
        }
    });
    targets.into_iter().flatten().collect()
}

/// `bytes` の `count` 個目の命令が、飛び先を命令の中に持つ分岐か。
fn direct(bytes: &[u8], count: usize) -> bool {
    let mut at = 0usize;
    let mut last = None;
    for _ in 0..count {
        let inst = decode(&bytes[at..], CODE).unwrap();
        at = at.wrapping_add(usize::from(inst.len));
        last = Some(inst.op);
    }
    matches!(last, Some(Op::Jmp { target: Target::Direct(_) } | Op::Call { target: Target::Direct(_) } | Op::Jcc { .. } | Op::Loop { .. }))
}

/// 解読だけで求めた外形は、同じ引数で持ち上げたブロックの先頭・終わり・命令の数・行き先と等しい (境界・上限・分岐・
/// 持ち上げない命令・解読できないバイトのどれで終わっても)。
#[test]
fn an_outline_agrees_with_the_lifted_block() {
    let mut rng = Rng::new(0x0A71);
    let (mut forks, mut jumps, mut anywhere, mut gated) = (0usize, 0usize, 0usize, 0usize);
    for _ in 0..20_000u32 {
        match outline_agrees(&mut rng) {
            (Stop::Branch, 2) => forks += 1,
            (Stop::Branch, 1) => jumps += 1,
            (Stop::Branch, _) => anywhere += 1,
            (Stop::Gate, _) => gated += 1,
            _ => {}
        }
    }
    assert!(forks > 1000 && jumps > 1000 && anywhere > 1000 && gated > 100, "分岐 {forks}・{jumps}・{anywhere}、境界 {gated}");
}

/// 無作為な命令の一つの扱いが、持ち上げの実際と同じ。解読できなければ `None`。
pub(super) fn support_is_lifted(rng: &mut Rng) -> Option<Support> {
    let mut bytes = instruction_bytes(rng, &[0x66, 0xF2, 0xF3, 0x2E, 0x3E], 3);
    let Ok(inst) = decode(&bytes, CODE) else { return None };
    bytes.truncate(usize::from(inst.len));
    let block = lift(&mut Code { base: CODE, bytes: &bytes }, CODE, None, BlockLimit::MAX);
    let lifted = block.steps.len() == 1;
    assert_eq!(lifted, !matches!(support(inst.op), Support::Stops(_)), "{:?} {bytes:02X?}", inst.op);
    if !lifted {
        assert_eq!(block.stop, Stop::Unlifted, "{:?}", inst.op);
    }
    Some(support(inst.op))
}

/// 無作為な命令の列の区切りが、持ち上げたブロックの終わりと同じ。命令の数と終わった理由。
pub(super) fn extent_ends(rng: &mut Rng) -> (usize, Stop) {
    let mut bytes = Vec::new();
    for _ in 0..8 {
        match rng.below(5) {
            0 | 1 => bytes.extend(decodable(rng)),
            2 => bytes.extend(sse_program(rng, 2)),
            3 => bytes.extend(x87_program(rng, 1)),
            _ => bytes.extend(mmx_program(rng, 1)),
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
    assert_eq!((block.steps.len(), block.stop), (taken, stop), "{bytes:02X?}");
    (taken, stop)
}

/// 無作為な命令の列の外形が、持ち上げたブロックと同じ。終わった理由と、行き先の数。
pub(super) fn outline_agrees(rng: &mut Rng) -> (Stop, usize) {
    let mut bytes = Vec::new();
    for _ in 0..rng.below(5) {
        bytes.extend(decodable(rng));
    }
    // 分岐を終わりに置く: 短い Jcc・LOOP・JMP・CALL、間接の JMP・RET。
    match rng.below(8) {
        0 | 1 => bytes.extend([0x70 | (rng.byte() & 15), rng.byte()]),
        2 => bytes.extend([0xE0 | (rng.byte() & 3), rng.pick(&[0u8, 0x10, 0xF0]).unwrap()]),
        3 => bytes.extend([0xEB, rng.byte()]),
        4 => bytes.extend([0xE8, rng.byte(), 0, 0, 0]),
        5 => bytes.extend([0xFF, 0xE0 | (rng.byte() & 7)]),
        6 => bytes.push(0xC3),
        _ => {}
    }
    let gate = (rng.below(4) == 0).then(|| {
        let at = CODE.strict_add(u32::try_from(rng.below(12)).unwrap());
        Gate { first: at, last: at }
    });
    let limit = some_limit(rng);
    let block = lift(&mut Code { base: CODE, bytes: &bytes }, CODE, gate, limit);
    let got = outline(&mut Code { base: CODE, bytes: &bytes }, CODE, gate, limit);
    // 前の命令が決めたレジスタの値で飛び先が定数になることはあるが、最後の命令のバイトだけでは決まらない。
    let known = block.stop != Stop::Branch || direct(&bytes, block.steps.len());
    let expected = if known { targets_of(&block) } else { Vec::new() };
    assert_eq!((got.start, got.end, got.insts), (block.start(), block.end(), block.steps.len()), "{bytes:02X?} {gate:?}");
    assert_eq!(got.targets().collect::<Vec<_>>(), expected, "{bytes:02X?} {gate:?}");
    (block.stop, got.targets().count())
}
