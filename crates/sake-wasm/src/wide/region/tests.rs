use super::*;

mod measure;
use sake_harness::wide::Guest;
use sake_meter::Off;
use crate::{compiler::Passes, wide::dispatch::Arch};

/// 欄ごとの直接の走査と同じ答えを、空の領域・複数のブロック・無作為な命令列でも得る。
#[test]
fn shared_slots_match_the_direct_state_scan() {
    fn check<M: Arch>(blocks: &[Block<M>]) {
        let changed: Vec<_> = M::Input::all().filter(|input| blocks.iter().any(|block| block.steps.iter().any(|step| super::super::changes(block, step).iter().any(|(other, _)| M::slot(*other) == M::slot(*input))))).collect();
        let flags = blocks.iter().any(|block| block.steps.iter().any(|step| flags_write(block, step) != FlagsWrite::Unchanged));
        let actual = Shared::of(blocks);
        assert_eq!(actual.changed, changed);
        assert_eq!(actual.flags, flags);
    }
    fn cases<M: Arch>() where M::Cpu: Guest {
        check::<M>(&[]);
        for seed in 0..64u64 {
            let blocks: Vec<_> = (0..3u64).map(|part| {
                let raw = super::super::state_cases::lifted::<M>(seed.saturating_mul(3).saturating_add(part));
                crate::tier::optimize(raw, Passes::default(), &mut Off).block
            }).collect();
            check(&blocks);
        }
    }
    cases::<sake_ssa::x64::X64>();
    cases::<sake_ssa::arm64::Arm64>();
}

fn original_probe<M: Target>(block: &Block<M>, full: bool) -> Option<bool> {
    Sketch::new(block, None, full, None).map(|sketch| sketch.reads(M::Input::FLAGS))
}

fn compare_probe<M: Target>(block: &Block<M>) {
    for full in [false, true] {
        assert_eq!(flags::probe(block, full), original_probe(block, full), "{full} {block:#?}");
    }
}

/// 同じ領域を従来の見通しによる調査と、根だけの調査で作る。バイト列も拒否も一致する。
fn compare_regions<M: Arch>(head: &super::super::head::Head, blocks: &[Block<M>], continuation: Option<&Continuation<Addr64>>) -> bool {
    for block in blocks {
        compare_probe(block);
    }
    let Some(ways) = blocks.iter().map(Way::of).collect::<Option<Vec<_>>>() else { return false };
    let old_need = |block: &Block<M>, full| original_probe(block, full).map_or(1, u32::from);
    let mut made = false;
    for path in [super::super::MemoryPath::Guarded, super::super::MemoryPath::ImportOnly] {
        let old = module_with_need(head, blocks, &ways, continuation, path, old_need);
        let new = module(head, blocks, &ways, continuation, path);
        assert!(old == new, "{path:?}: flags demand changed the emitted module");
        made |= new.is_some();
        if let Some(bytes) = new {
            wasmparser::Validator::new().validate_all(&bytes).unwrap();
        }
    }
    made
}

#[test]
fn flag_demand_probes_match_the_whole_sketch_on_lifted_blocks() {
    fn check<M: Arch>() where M::Cpu: Guest {
        let head = super::super::head::Head::new();
        let mut made = 0usize;
        for seed in 0..64u64 {
            let raw = super::super::state_cases::lifted::<M>(seed);
            let small = crate::tier::optimize(raw.clone(), Passes::default(), &mut Off).block;
            for block in [&raw, &small] {
                made = made.strict_add(usize::from(compare_regions(&head, core::slice::from_ref(block), None)));
            }
            let mut broken = raw;
            broken.nodes.push(sake_ssa::ir::Node::Bin(sake_ssa::ir::Bin::Add, Value(u32::MAX), Value(u32::MAX)));
            compare_probe(&broken);
            assert!(!compare_regions(&head, core::slice::from_ref(&broken), None));
            broken.steps.clear();
            compare_probe(&broken);
        }
        assert!(made != 0);
    }
    check::<sake_ssa::x64::X64>();
    check::<sake_ssa::arm64::Arm64>();
}

/// 実際の命令列を、指定の番地から持ち上げる。
fn lifted_region<M: Arch>(bytes: &[u8], offsets: &[u64]) -> Vec<Block<M>> {
    use sake_cpu::exec::BlockLimit;
    use sake_harness::Flat;
    use sake_harness::wide::{CODE, READ_ONLY};
    use sake_ssa::Rounding;
    let mut ram = Flat { base: CODE, read_only: READ_ONLY, bytes: vec![0; 0x6000] };
    ram.bytes.get_mut(..bytes.len()).unwrap().copy_from_slice(bytes);
    offsets.iter().map(|offset| M::lift(&mut ram.clone(), Addr64::new(CODE.strict_add(*offset)), None, BlockLimit::MAX, Rounding::Rounded)).collect()
}

#[test]
fn flag_demand_probes_keep_joined_branches_faults_and_continuations() {
    use sake_harness::wide::CODE;
    use sake_ssa::{arm64::Arm64, x64::X64};
    let head = super::super::head::Head::new();
    // cmp rax,rcx; jmp +0; mov rbx,[rsi]; jne +2; jmp 0; jmp +0
    let x64 = lifted_region::<X64>(&[0x48, 0x39, 0xC8, 0xEB, 0, 0x48, 0x8B, 0x1E, 0x75, 2, 0xEB, 0xF4, 0xEB, 0], &[0, 5, 10, 12]);
    assert_eq!(flags::probe(&x64[0], false), Some(false));
    assert_eq!(flags::probe(&x64[0], true), Some(true));
    assert_eq!(flags::probe(&x64[1], false), Some(true));
    assert!(compare_regions(&head, &x64, None));
    // cmp x1,x3; b +4; ldr x4,[x0]; b.ne +8; b -16; b +4
    let words = [0xEB03_003Fu32, 0x1400_0001, 0xF940_0004, 0x5400_0041, 0x17FF_FFFC, 0x1400_0001];
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let arm = lifted_region::<Arm64>(&bytes, &[0, 8, 16, 20]);
    assert!(compare_regions(&head, &arm, None));
    // call 12; dec rcx; jne 0; hlt; hlt; ret
    let call = lifted_region::<X64>(&[0xE8, 7, 0, 0, 0, 0x48, 0xFF, 0xC9, 0x75, 0xF6, 0xF4, 0xF4, 0xC3], &[0, 5, 12]);
    let resume = Continuation { target: Addr64::new(CODE.strict_add(5)), returns: vec![Addr64::new(CODE.strict_add(12))] };
    assert!(compare_regions(&head, &call, Some(&resume)));
    // Arm の呼び出し: bl +16; subs x1,x1,#1; b.ne -8; brk; ret
    let words = [0x9400_0004u32, 0xF100_0421, 0x54FF_FFC1, 0xD420_0000, 0xD65F_03C0];
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    let arm_call = lifted_region::<Arm64>(&bytes, &[0, 4, 16]);
    let resume = Continuation { target: Addr64::new(CODE.strict_add(4)), returns: vec![Addr64::new(CODE.strict_add(16))] };
    assert!(compare_regions(&head, &arm_call, Some(&resume)));
}
