//! 数え方の試験 (生成した命令の列での試験は sake-bench の codegen にある)。

use wasmparser::{BlockType, Operator};

use super::{Kind, path};

#[test]
fn every_kind_has_a_distinct_name() {
    let names: std::collections::BTreeSet<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
    assert_eq!(names.len(), Kind::ALL.len());
    for (at, kind) in Kind::ALL.iter().enumerate() {
        assert_eq!(kind.slot(), at);
    }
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

