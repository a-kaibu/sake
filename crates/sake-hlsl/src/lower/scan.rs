//! 繰り返しを、書き並べるか命令の繰り返しにするかを決めるために、文と命令を調べる。

use crate::tree::Statement;
use crate::lower::clean::walk;
use crate::lower::code::{Cell, Op, Step};

/// 途中で抜ける文を持つか。
///
/// # 契約
/// - 後: 途中で抜ける文を持つなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Statement) -> bool)]
pub(super) fn forks(own: &Statement) -> bool {
    use crate::tree::Action;
    match &own.action {
        Action::Break | Action::Continue | Action::Return(_) | Action::Discard => true,
        Action::If(_, then, other) => forks(then) || other.as_ref().is_some_and(|other| forks(other)),
        Action::Switch(_, groups) => groups.iter().flat_map(|group| &group.body).any(forks),
        Action::Block(all) => all.iter().any(forks),
        Action::For(_, _, _, body) | Action::While(_, body) | Action::Do(body, _) => forks(body),
        Action::Empty | Action::Express(_) | Action::Declare(_) => false,
    }
}

/// 中に繰り返しを持つか。
///
/// # 契約
/// - 後: 中に繰り返しを持つなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Statement) -> bool)]
pub(super) fn holds(own: &Statement) -> bool {
    use crate::tree::Action;
    match &own.action {
        Action::For(..) | Action::While(..) | Action::Do(..) => true,
        Action::If(_, then, other) => holds(then) || other.as_ref().is_some_and(|other| holds(other)),
        Action::Block(all) => all.iter().any(holds),
        Action::Switch(_, groups) => groups.iter().flat_map(|group| &group.body).any(holds),
        Action::Empty | Action::Express(_) | Action::Declare(_) | Action::Return(_) | Action::Break | Action::Continue | Action::Discard => false,
    }
}

/// 開くより、繰り返したまま実行するほうがよい命令を持つか。
///
/// # 契約
/// - 後: 開くより、繰り返したまま実行するほうがよい命令を持つなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> bool)]
pub(super) fn heavy(steps: &[Step]) -> bool {
    let mut found = false;
    walk(steps, &mut |step| {
        found |= match step {
            Step::Do(own) => own.fetch.is_some() || matches!(own.op, Op::SINCOS | Op::EXP | Op::LOG | Op::MOVC),
            Step::If { .. } | Step::Loop(_) | Step::Switch(..) => true,
            Step::Copy(_) | Step::Hole(_) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => false,
        };
    });
    found
}

/// 読む成分のどれかが `test` に当てはまるか。
///
/// # 契約
/// - 後: 読む成分のどれかが `test` に当てはまるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], _) -> bool)]
pub(super) fn reads(steps: &[Step], test: impl Fn(Cell) -> bool) -> bool {
    let mut found = false;
    walk(steps, &mut |step| {
        if let Step::Do(own) = step {
            found |= own.array.is_some() || own.sources.iter().flatten().any(|&cell| test(cell));
        }
    });
    found
}

/// 値を作るだけの命令の並びか。
///
/// # 契約
/// - 後: 値を作るだけの命令の並びなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> bool)]
pub(super) fn pure(steps: &[Step]) -> bool {
    steps.iter().all(|step| match step {
        Step::Do(own) => own.outs.iter().flatten().all(|out| matches!(out.target, crate::lower::code::Target::Value(_))),
        Step::Hole(_) => true,
        Step::Copy(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => false,
    })
}

/// 繰り返しを抜けるかを決める値。
///
/// # 契約
/// - 後: 繰り返しを抜けるかを決める値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: found
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &mut Vec<Cell>) -> bool)]
pub(super) fn exits(steps: &[Step], found: &mut Vec<Cell>) -> bool {
    let mut any = false;
    for step in steps {
        any |= match step {
            Step::BreakIf(cell, _) => {
                found.push(*cell);
                true
            }
            Step::Break | Step::Return => true,
            Step::If { test, then, other, .. } => {
                let own = exits(then, found) | exits(other, found);
                if own {
                    found.push(*test);
                }
                own
            }
            Step::Do(_) | Step::Copy(_) | Step::Hole(_) | Step::Loop(_) | Step::Switch(..) | Step::Continue | Step::Discard(..) => false,
        };
    }
    any
}

/// `return` を持つか。
///
/// # 契約
/// - 後: `return` を持つなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Statement) -> bool)]
pub(super) fn returns(own: &Statement) -> bool {
    use crate::tree::Action;
    match &own.action {
        Action::Return(_) => true,
        Action::If(_, then, other) => returns(then) || other.as_ref().is_some_and(|other| returns(other)),
        Action::Block(all) => all.iter().any(returns),
        Action::For(_, _, _, body) | Action::While(_, body) | Action::Do(body, _) => returns(body),
        Action::Switch(_, groups) => groups.iter().flat_map(|group| &group.body).any(returns),
        Action::Empty | Action::Express(_) | Action::Declare(_) | Action::Break | Action::Continue | Action::Discard => false,
    }
}
