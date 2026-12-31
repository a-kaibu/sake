//! 生成した命令の数の試験。

use sake_census::{Kind, census};

use super::{FIXTURES, find, first_difference, generate, listing, measure, scenario};
use crate::table::Table;

#[test]
fn every_fixture_lifts_whole_and_has_a_distinct_name() {
    let mut names = std::collections::BTreeSet::new();
    for fixture in FIXTURES {
        assert!(names.insert(fixture.name), "{} が二つある", fixture.name);
        assert_eq!(find(fixture.name).map(|found| found.code), Some(fixture.code));
        assert_eq!(scenario(*fixture), format!("codegen.{}", fixture.name));
        let generated = generate(*fixture).unwrap();
        assert!(!generated.wasm.listing.is_empty());
    }
    assert!(find("無い").is_none());
}

#[test]
fn the_census_sorts_each_operator_into_its_kind() {
    for fixture in FIXTURES {
        let generated = generate(*fixture).unwrap();
        let wasm = &generated.wasm;
        // 最適化の段は、種類の分からない命令を作らない。
        assert_eq!(wasm.all[Kind::Other.slot()], 0, "{}:\n{}", fixture.name, wasm.listing);
        // 筋は全ての命令の部分で、入口で実行中の印を書いて EFLAGS を読み (TF)、最後の出口でつなぐ。
        for kind in Kind::ALL {
            assert!(wasm.path[kind.slot()] <= wasm.all[kind.slot()], "{} {}", fixture.name, kind.name());
        }
        assert!(wasm.path[Kind::State.slot()] >= 2, "{}", fixture.name);
        assert_eq!(wasm.path[Kind::Chain.slot()], 1, "{}", fixture.name);
        // 一覧の行の数は命令の数。
        assert_eq!(u64::try_from(wasm.listing.lines().count()).unwrap(), wasm.all.iter().sum::<u64>());
        assert_eq!(u64::try_from(wasm.listing.lines().filter(|line| line.starts_with('>')).count()).unwrap(), wasm.path.iter().sum::<u64>());
    }
    // 読み書きする列だけがゲストの記憶を読み書きし、読み書きの遅い経路で import を呼ぶ。
    let load_store = generate(find("load-store").unwrap()).unwrap().wasm;
    assert!(load_store.path[Kind::Guest.slot()] > 0);
    assert_eq!(load_store.path[Kind::Helper.slot()], 0, "速い経路が当たる筋では import を呼ばない");
    assert_eq!(load_store.all[Kind::Helper.slot()], 3);
    let cmp = generate(find("cmp-jb").unwrap()).unwrap().wasm;
    assert_eq!(cmp.all[Kind::Guest.slot()], 0);
    assert_eq!(cmp.all[Kind::Float.slot()], 0, "整数だけの列は浮動小数点の命令を作らない");
    // SSE の計算は Wasm の浮動小数点の命令で行い、筋の上にある (MXCSR が既定で値が例外を起こさないとき)。
    let sse = generate(find("sse-loop").unwrap()).unwrap().wasm;
    assert!(sse.path[Kind::Float.slot()] > 0, "{}", sse.listing);
    assert!(census(b"\0asm\x01\0\0\0").is_err(), "関数の無い module は拒む");
    assert!(census(b"not wasm").is_err());
}

#[test]
fn the_ssa_census_tells_flag_work_from_the_rest() {
    let mov = generate(find("mov-jmp").unwrap()).unwrap().ssa;
    assert_eq!(mov.flags, 0, "フラグを変えない列はフラグの演算を作らない:\n{}", mov.listing);
    for name in ["cmp-jb", "test-jz", "count-loop"] {
        let ssa = generate(find(name).unwrap()).unwrap().ssa;
        assert!(ssa.flags <= ssa.main, "{name}");
    }
    let load_store = generate(find("load-store").unwrap()).unwrap().ssa;
    assert_eq!(load_store.effects, 3);
}

/// DEC の後の JNZ は、書き戻す結果を 0 と比べる。減らす前の値と 1 を比べると、毎周の命令が増える。
#[test]
fn a_decrement_branch_compares_its_result_with_zero() {
    let listing = generate(find("count-loop").unwrap()).unwrap().wasm.listing;
    assert!(listing.lines().all(|line| !line.ends_with("I32Eq")), "{listing}");
}

#[test]
fn measured_rows_cover_every_kind() {
    let mut table = Table::new();
    let fixture = find("cmp-jb").unwrap();
    let generated = measure(&mut table, fixture).unwrap();
    for kind in Kind::ALL {
        for prefix in ["wasm", "path"] {
            assert!(table.contains_key(&("codegen.cmp-jb".to_owned(), format!("{prefix}.{}", kind.name()))));
        }
    }
    let total = table[&("codegen.cmp-jb".to_owned(), "path.total".to_owned())];
    assert_eq!(total, generated.wasm.path.iter().sum::<u64>());
    assert_eq!(table[&("codegen.cmp-jb".to_owned(), "ssa.flags".to_owned())], generated.ssa.flags);
}

#[test]
fn listings_are_deterministic() {
    for fixture in FIXTURES {
        let once = listing(*fixture, &generate(*fixture).unwrap());
        let twice = listing(*fixture, &generate(*fixture).unwrap());
        assert_eq!(first_difference(&once, &twice), None);
        let changed = once.replacen("I32Add", "I32Sub", 1);
        if changed != once {
            assert!(first_difference(&once, &changed).unwrap().contains("行目"));
        }
        assert!(first_difference(&once, &format!("{once}x\n")).unwrap().contains("(終わり)"));
    }
}

/// `program` の無作為な命令の列を最適化の段で訳した module に種類の分からない命令が無いことを確かめ、`wanted` の作用の数を返す。
fn counted_only(program: fn(&mut sake_harness::Rng, usize) -> Vec<u8>, wanted: fn(&sake_ssa::ir::Effect) -> bool) -> usize {
    let mut found = 0usize;
    for seed in 0..400u64 {
        let mut rng = sake_harness::Rng::new(seed);
        let code = sake_harness::looping(program(&mut rng, 1usize.wrapping_add(usize::try_from(seed % 16).unwrap())));
        let mut bus = sake_harness::Code { base: super::BASE, bytes: &code };
        let prepared = sake_wasm::tier::prepare(&mut bus, super::BASE, None, sake_wasm::TargetProfile::OPTIMIZING.block_limit, &mut sake_meter::Off);
        // 先頭の命令を持ち上げない列は、最適化の段へ来ない。
        if prepared.block.steps.is_empty() {
            continue;
        }
        found = found.wrapping_add(prepared.block.effects.iter().filter(|effect| wanted(effect)).count());
        // x87 の値を倍精度で持つ形と、80 ビットのまま持つ形。
        for imports in [sake_wasm::head::Imports::Memory, sake_wasm::head::Imports::Float] {
            let module = sake_wasm::tier::module(&sake_wasm::head::Head::new(imports), &prepared.block).unwrap();
            let counted = census(&module).unwrap();
            assert_eq!(counted.all[Kind::Other.slot()], 0, "種 {seed}:\n{}", counted.listing);
        }
    }
    found
}

/// 最適化の段が x87 の命令の列に作る命令は、どれも種類の分かる命令 (無作為な x87 の命令の列で、種類の分からない命令が無い)。
#[test]
fn x87_blocks_use_only_counted_operators() {
    let x87 = counted_only(sake_harness::x87_program, |effect| matches!(effect, sake_ssa::ir::Effect::X87(step) if matches!(step.op, sake_ssa::ir::Unit::X87(_))));
    assert!(x87 > 2000, "x87 の命令が {x87} 個しか無い");
}

/// 最適化の段が MMX の命令の列に作る命令は、どれも種類の分かる命令 (無作為な MMX の命令の列で、種類の分からない命令が無い)。
#[test]
fn mmx_blocks_use_only_counted_operators() {
    let mmx = counted_only(sake_harness::mmx_run, |effect| matches!(effect, sake_ssa::ir::Effect::X87(step) if matches!(step.op, sake_ssa::ir::Unit::Mmx(_))));
    assert!(mmx > 2000, "MMX の命令が {mmx} 個しか無い");
}
