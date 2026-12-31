//! 同じ量のレジスタシフトと、要素ごとの量のシフトを実際の命令から照合する。
use sake_arm64::{Cpu, Size, Vreg};
use sake_arm64::fp::Status;
use sake_harness::wide::Case;
use sake_ssa::arm64::{Arm64, Block};
use sake_ssa::ir::{Node, vector::Packed};
use sake_ssa::simplify::simplify;
use sake_wasm::abi::Code;
use sake_wasm::wide::{head::Head, module};
use wasmparser::{Parser, Payload};
use wasmi::Engine;

use crate::wide_module::{Loaded, Table, compare, lifted};
use super::{program, x};

const DATA: u128 = 0x8000_0000_0000_0001_7FFF_FFFF_FFFF_FFFE;

fn shifts(block: &Block) -> usize {
    block.nodes.iter().filter(|node| matches!(node, Node::Packed(Packed::Shift(..)))).count()
}

fn module_size(block: &Block, head: &Head) -> (usize, usize) {
    let bytes = module::<Arm64>(head, core::slice::from_ref(block)).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let mut instructions = 0usize;
    for item in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(body) = item.unwrap() {
            let count = body.get_operators_reader().unwrap().into_iter().map(Result::unwrap).count();
            instructions = instructions.strict_add(count);
        }
    }
    (bytes.len(), instructions)
}

fn entry(case: &mut Case<Cpu>, value: u128, count: u8) {
    // 下位のバイトだけがシフト量になる。DUP の結果そのものには上位のビットも残る。
    let word = 0x8123_4567_89AB_CD00 | u64::from(count);
    case.cpu.set(x(3), Size::X, word);
    case.cpu.set_vector(Vreg::new(1), value);
    case.cpu.set_vector(Vreg::new(3), u128::from(word));
    case.cpu.status = if count & 1 == 0 { Status::CLEAR } else { Status::SATURATED };
}

fn domain(case: &mut Case<Cpu>, block: &Block, loaded: &mut Loaded<Arm64>) {
    entry(case, DATA, 0);
    assert_eq!(compare("一様なシフト", loaded, block, case, 2), (Code::Short, 0));
    for count in 0..=u8::MAX {
        entry(case, DATA, count);
        assert_eq!(compare("一様なシフト", loaded, block, case, 3), (Code::Next, 3));
    }
    for value in [0, u128::MAX, 0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210] {
        for count in [0, 1, 7, 8, 15, 16, 31, 32, 63, 64, 127, 128, 129, 255] {
            entry(case, value, count);
            assert_eq!(compare("シフトの端", loaded, block, case, 3), (Code::Next, 3));
        }
    }
}

#[test]
fn uniform_vector_shifts_use_two_vector_shifts_and_match_the_reference() {
    let head = Head::new();
    let engine = Engine::default();
    for (dup, lane_shift) in [
        (0x4E01_0C62, 0x4E22_4420u32),
        (0x4E02_0C62, 0x4E62_4420),
        (0x4E04_0C62, 0x4EA2_4420),
        (0x4E08_0C62, 0x4EE2_4420),
    ] {
        for word in [lane_shift, lane_shift | 1 << 29] {
            // GPR の DUP と V3 の 0 番目の要素の DUP は、入口の両者を同じ値にすれば同じ状態になる。
            // 後者は Packed::Shuffle なので要素ごとのシフトを使う対照。
            let mut direct = program(&[dup, word, 0x1400_0001], 0);
            let mut control = program(&[dup ^ 0x800, word, 0x1400_0001], 0);
            let raw = [lifted::<Arm64>(&direct), lifted::<Arm64>(&control)];
            assert!(raw.iter().all(|block| block.steps.len() == 3));
            for blocks in [&raw, &raw.each_ref().map(|block| simplify(block))] {
                assert_eq!(shifts(&blocks[0]), 2);
                assert!(shifts(&blocks[1]) > 2);
                let (bytes, ops) = module_size(&blocks[0], &head);
                let (old_bytes, old_ops) = module_size(&blocks[1], &head);
                assert!(bytes < old_bytes && ops < old_ops);
                for (case, block) in [(&mut direct, &blocks[0]), (&mut control, &blocks[1])] {
                    let mut loaded = Loaded::new(&engine, &head, block, case, Table::Empty);
                    domain(case, block, &mut loaded);
                }
            }
        }
    }
}

#[test]
fn the_other_vector_shifts_keep_the_per_lane_path() {
    let engine = Engine::default();
    let head = Head::new();
    // 量が入力の V2、64 ビットの形、違う幅の DUP、丸め、飽和、丸めと飽和。
    for words in [
        &[0x4EA2_4420, 0x1400_0001][..],
        &[0x0E01_0C62, 0x0E22_4420, 0x1400_0001],
        &[0x4E01_0C62, 0x4E62_4420, 0x1400_0001],
        &[0x4E01_0C62, 0x4E22_5420, 0x1400_0001],
        &[0x4E01_0C62, 0x4E22_4C20, 0x1400_0001],
        &[0x4E01_0C62, 0x4E22_5C20, 0x1400_0001],
    ] {
        let mut case = program(words, 0);
        let raw = lifted::<Arm64>(&case);
        let steps = u64::try_from(words.len()).unwrap();
        assert_eq!(u64::try_from(raw.steps.len()).unwrap(), steps);
        for block in [&raw, &simplify(&raw)] {
            assert!(shifts(block) > 2);
            let mut loaded = Loaded::new(&engine, &head, block, &case, Table::Empty);
            for count in [0, 1, 8, 32, 64, 128, 255] {
                entry(&mut case, DATA, count);
                case.cpu.set_vector(Vreg::new(2), 0xFFFF_FFC0_0000_0020_0000_0001_0000_0000 | u128::from(count));
                assert_eq!(compare("要素ごとのシフト", &mut loaded, block, &case, steps), (Code::Next, steps));
            }
        }
    }
}
