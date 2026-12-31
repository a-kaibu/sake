//! 領域のフラグ調査と、本体を作る時間を同じ命令列で比べる。
use std::cell::Cell;
use std::hint::black_box;
use std::time::Instant;

use sake_harness::wide::{CODE, Guest, case};
use sake_ssa::lift::Reach;

use super::{lifted_region, original_probe};
use super::super::{flags, module, module_with_need, Target};
use crate::wide::{MemoryPath, dispatch::Arch, head::Head};
use crate::ways::{Way, flags_through};
use sake_ssa::ir::Block;
use sake_ssa::isa::Word;
use sake_isa::Addr64;
use crate::{compiler::Passes, tier::optimize};
use sake_meter::Off;

const ORDER: [bool; 8] = [true, false, false, true, false, true, true, false];
const ATTEMPTS: u64 = 128;
const REPEATS: usize = 16;

struct Joined<M: Target> {
    blocks: Vec<Block<M>>,
    ways: Vec<Way<M::Word>>,
}

/// 実際の x64 の JNE rel32 (領域の入口に戻るか、次のブロックに進む)。
fn x64_branch(bytes: &mut Vec<u8>) {
    let back = 0i32.strict_sub(i32::try_from(bytes.len().strict_add(6)).unwrap());
    bytes.extend_from_slice(&[0x0F, 0x85]);
    bytes.extend_from_slice(&back.to_le_bytes());
}

/// 実際の Arm64 の B.NE (領域の入口に戻るか、次のブロックに進む)。
fn arm_branch(bytes: &mut Vec<u8>) {
    assert!(bytes.len().is_multiple_of(4));
    let words = u32::try_from(bytes.len().strict_div(4)).unwrap();
    let back = 0u32.wrapping_sub(words) & 0x7_FFFF;
    bytes.extend_from_slice(&(0x5400_0001 | back.wrapping_shl(5)).to_le_bytes());
}

/// 既存の機械語の場合の作り方から三つの本物のブロックを作る。予定の境と分岐になったものだけを集める。
fn corpus<M: Arch>(branch: fn(&mut Vec<u8>)) -> Vec<Joined<M>> where M::Cpu: Guest {
    let mut regions = Vec::new();
    for seed in 0..ATTEMPTS {
        let mut bytes = Vec::new();
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        for at in 0..3u64 {
            starts.push(u64::try_from(bytes.len()).unwrap());
            let input = case::<M::Cpu>(seed.strict_mul(3).strict_add(at), 4, |ram, pc| {
                let inst = M::decode(ram, Addr64::new(pc)).ok()?;
                matches!(M::reach(inst), Reach::Inside).then_some(false)
            });
            bytes.extend_from_slice(input.ram.bytes.get(..input.len).unwrap());
            branch(&mut bytes);
            ends.push(CODE.strict_add(u64::try_from(bytes.len()).unwrap()));
        }
        let blocks: Vec<_> = lifted_region::<M>(&bytes, &starts).into_iter().map(|block| optimize(block, Passes::default(), &mut Off).block).collect();
        if !blocks.iter().zip(&ends).all(|(block, end)| block.end.long() == *end) {
            continue;
        }
        let Some(ways) = blocks.iter().map(Way::of).collect::<Option<Vec<_>>>() else { continue };
        if ways.iter().zip(&ends).all(|(way, end)| match *way {
            Way::Fork(_, a, b) => {
                let targets = [a.long(), b.long()];
                targets.contains(&CODE) && targets.contains(end)
            }
            Way::To(_) | Way::Anywhere(_) => false,
        }) {
            regions.push(Joined { blocks, ways });
        }
    }
    regions
}

fn old_need<M: Target>(block: &Block<M>, full: bool) -> u32 {
    original_probe(block, full).map_or(1, u32::from)
}

fn through<M: Target>(region: &Joined<M>, need: impl Fn(&Block<M>, bool) -> u32) -> Vec<(u32, bool)> {
    flags_through(&region.blocks, &region.ways, 1, need, |_| None)
}

fn emit<M: Target>(head: &Head, region: &Joined<M>, path: MemoryPath, old: bool) -> Option<Vec<u8>> {
    if old {
        module_with_need(head, &region.blocks, &region.ways, None, path, old_need)
    } else {
        module(head, &region.blocks, &region.ways, None, path)
    }
}

/// 調査の呼ばれ方を別に数え、本体のバイト列も確かめてから、時計の外で計測の入力を決める。
fn verified<M: Target>(head: &Head, regions: Vec<Joined<M>>) -> (Vec<Joined<M>>, [usize; 2], usize) {
    let mut accepted = Vec::new();
    let mut probes = [0usize; 2];
    let mut bytes = 0usize;
    for region in regions {
        let calls = Cell::new([0usize; 2]);
        let old = through(&region, |block, full| {
            let mut counts = calls.get();
            let slot = &mut counts[usize::from(full)];
            *slot = slot.strict_add(1);
            calls.set(counts);
            old_need(block, full)
        });
        assert_eq!(old, through(&region, flags::need));
        let before = emit(head, &region, MemoryPath::Guarded, true);
        assert_eq!(before, emit(head, &region, MemoryPath::Guarded, false));
        let imports = emit(head, &region, MemoryPath::ImportOnly, true);
        assert_eq!(imports, emit(head, &region, MemoryPath::ImportOnly, false));
        if let (Some(guarded), Some(imports)) = (before, imports) {
            for module in [&guarded, &imports] {
                wasmparser::Validator::new().validate_all(module).unwrap();
            }
            for (total, count) in probes.iter_mut().zip(calls.get()) {
                *total = total.strict_add(count);
            }
            bytes = bytes.strict_add(guarded.len());
            accepted.push(region);
        }
    }
    (accepted, probes, bytes)
}

fn measure<M: Arch>(name: &str, branch: fn(&mut Vec<u8>)) where M::Cpu: Guest {
    let head = Head::new();
    let generated = corpus::<M>(branch);
    let complete = generated.len();
    let (regions, probes, bytes) = verified(&head, generated);
    let count = regions.len();
    let nodes: usize = regions.iter().flat_map(|region| &region.blocks).map(|block| block.nodes.len()).sum();
    assert!(count >= 32, "only {count} complete emitted regions");
    let mut nanos = [[0u128; 2]; ORDER.len()];
    for (slot, old) in nanos.iter_mut().zip(ORDER) {
        let start = Instant::now();
        for _ in 0..REPEATS {
            for region in &regions {
                let needs = if old { through(region, old_need) } else { through(region, flags::need) };
                drop(black_box(needs));
            }
        }
        slot[0] = start.elapsed().as_nanos();
        let start = Instant::now();
        for _ in 0..REPEATS {
            for region in &regions {
                drop(black_box(emit(&head, region, MemoryPath::Guarded, old)));
            }
        }
        slot[1] = start.elapsed().as_nanos();
    }
    println!("region_flags arch={name} attempts={ATTEMPTS} complete={complete} emitted={count} nodes={nodes} probes={probes:?} bytes={bytes} repeats={REPEATS} old_order={ORDER:?} ns={nanos:?}");
}

/// この試験を選んだ実際の実行ファイルを、同じ runner の計測用の場所に写す。
fn capture_executable() {
    let Some(directory) = std::env::var_os("SAKE_REGION_FLAGS_CAPTURE") else { return };
    assert!(matches!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true")));
    let directory = std::fs::canonicalize(directory).unwrap();
    let runner_temp = std::fs::canonicalize(std::env::var_os("RUNNER_TEMP").unwrap()).unwrap();
    assert!(directory.starts_with(&runner_temp) && directory != runner_temp);
    assert!(directory.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("sake-region-flags.")));
    let source = std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
    let bytes = std::fs::copy(&source, directory.join("test-executable")).unwrap();
    assert_eq!(bytes, std::fs::metadata(&source).unwrap().len());
    std::fs::write(directory.join("source-path"), source.as_os_str().as_encoded_bytes()).unwrap();
    let cwd = std::env::current_dir().unwrap();
    std::fs::write(directory.join("working-dir"), cwd.as_os_str().as_encoded_bytes()).unwrap();
    for name in ["LD_LIBRARY_PATH", "SAKE_TEST_WASM"] {
        if let Some(value) = std::env::var_os(name) {
            std::fs::write(directory.join(name), value.as_encoded_bytes()).unwrap();
        }
    }
}

#[test]
fn flag_probe_paired_compilation() {
    if !matches!(std::env::var("SAKE_REGION_FLAGS_RUN").as_deref(), Ok("1")) {
        capture_executable();
        return;
    }
    measure::<sake_ssa::x64::X64>("x64", x64_branch);
    measure::<sake_ssa::arm64::Arm64>("arm64", arm_branch);
}
