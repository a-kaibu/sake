//! 生成した命令の数の試験。

use wasmparser::{BlockType, Operator};

use super::{FIXTURES, Kind, census, find, first_difference, generate, listing, measure, path, scenario};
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
fn every_kind_has_a_distinct_name() {
    let names: std::collections::BTreeSet<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
    assert_eq!(names.len(), Kind::ALL.len());
    for (at, kind) in Kind::ALL.iter().enumerate() {
        assert_eq!(kind.slot(), at);
    }
}

#[test]
fn the_census_sorts_each_operator_into_its_kind() {
    for fixture in FIXTURES {
        let generated = generate(*fixture).unwrap();
        let wasm = &generated.wasm;
        // 最適化の段は、種類の分からない命令を作らない。
        assert_eq!(wasm.all[Kind::Other.slot()], 0, "{}:\n{}", fixture.name, wasm.listing);
        // 筋は全ての命令の部分で、入口で状態の欄を読み、最後の出口でつなぐ。
        for kind in Kind::ALL {
            assert!(wasm.path[kind.slot()] <= wasm.all[kind.slot()], "{} {}", fixture.name, kind.name());
        }
        assert!(wasm.path[Kind::State.slot()] >= 9, "{}", fixture.name);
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
    assert!(census(b"\0asm\x01\0\0\0").is_err(), "関数の無い module は拒む");
    assert!(census(b"not wasm").is_err());
}

#[test]
fn the_path_skips_exits_and_follows_branches_out() {
    let empty = BlockType::Empty;
    let ops = [
        Operator::Block { blockty: empty },      // 0 筋
        Operator::I32Const { value: 1 },         // 1 筋
        Operator::BrIf { relative_depth: 0 },    // 2 筋 (移らない)
        Operator::If { blockty: empty },         // 3 筋 (成り立たない)
        Operator::Return,                        // 4
        Operator::End,                           // 5
        Operator::Br { relative_depth: 0 },      // 6 筋 → 9 の後へ
        Operator::I32Add,                        // 7
        Operator::Nop,                           // 8
        Operator::End,                           // 9
        Operator::Loop { blockty: empty },       // 10 筋
        Operator::Nop,                           // 11 筋
        Operator::Br { relative_depth: 0 },      // 12 筋 (ループへ戻るので終わる)
        Operator::End,                           // 13
        Operator::End,                           // 14
    ];
    let on = path(&ops);
    let expected = [true, true, true, true, false, false, true, false, false, false, true, true, true, false, false];
    assert_eq!(on, expected);
    // 関数の end で終わる。return で終わる。
    assert_eq!(path(&[Operator::Nop, Operator::End, Operator::Nop]), [true, true, false]);
    assert_eq!(path(&[Operator::Return, Operator::Nop]), [true, false]);
    // 外の外のブロックへの br。
    let nested = [
        Operator::Block { blockty: empty },
        Operator::Block { blockty: empty },
        Operator::Br { relative_depth: 1 },
        Operator::End,
        Operator::Nop,
        Operator::End,
        Operator::Nop,
        Operator::End,
    ];
    assert_eq!(path(&nested), [true, true, true, false, false, false, true, true]);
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
