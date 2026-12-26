//! 文と命令の並びの終わり方と、まとめられる枝か。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
use crate::tree::{Action, Statement};
use crate::lower::code::{Op, Step};

/// 命令の数。まとめられない命令があれば無い。
///
/// # 契約
/// - 拒む: まとめられない命令があれば `None`
/// - 後: 命令の数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> Option<usize>)]
pub(super) fn plain(steps: &[Step]) -> Option<usize> {
    steps.iter().try_fold(0_usize, |sum, step| match step {
        Step::Do(own) => {
            let writes = own.outs.iter().flatten().any(|out| !matches!(out.target, crate::lower::code::Target::Value(_)));
            (!writes).then(|| sum.saturating_add(1))
        }
        Step::Discard(..) => Some(sum),
        Step::Copy(_)
        | Step::If { .. }
        | Step::Loop(_)
        | Step::Switch(..)
        | Step::Break
        | Step::BreakIf(..)
        | Step::Continue
        | Step::Return
        | Step::Hole(_) => None,
    })
}

/// 隣の画素との差を使う命令があるか。
///
/// # 契約
/// - 後: 隣の画素との差を使う命令があるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> bool)]
pub(super) fn sloped(steps: &[Step]) -> bool {
    steps.iter().any(|step| match step {
        Step::Do(own) => matches!(
            own.op,
            Op::SAMPLE | Op::SAMPLE_B | Op::SAMPLE_C | Op::LOD | Op::DERIV_X | Op::DERIV_Y | Op::DERIV_X_COARSE | Op::DERIV_X_FINE | Op::DERIV_Y_COARSE | Op::DERIV_Y_FINE
        ),
        Step::Copy(_) | Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => false,
    })
}

/// 文の終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// 続く。
    Open,
    /// `break` を含む繰り返しで終わる。
    Loose,
    /// `break`
    Break,
    /// `return`
    Return,
    /// `break` と `return` に分かれる。
    Mixed,
}

/// 文 `own` の終わり方。
///
/// # 契約
/// - 後: 文 `own` の終わり方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Statement) -> End)]
pub(super) fn end(own: &Statement) -> End {
    match &own.action {
        Action::Break => End::Break,
        Action::Return(_) => End::Return,
        Action::Block(all) => ends(all),
        Action::If(_, then, other) => match (end(then), other.as_ref().map(|other| end(other)).absent(Absent::Omitted, End::Open)) {
            (End::Open | End::Loose, _) | (_, End::Open | End::Loose) => End::Open,
            (own, other) if own == other => own,
            (_, _) => End::Mixed,
        },
        Action::For(_, _, _, body) | Action::While(_, body) | Action::Do(body, _) => {
            if matches!(end(body), End::Break) { End::Loose } else { End::Open }
        }
        Action::Empty | Action::Express(_) | Action::Declare(_) | Action::Switch(..) | Action::Continue | Action::Discard => End::Open,
    }
}

/// 内側の繰り返しに入らない `continue` の位置。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 内側の繰り返しに入らない `continue` の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Statement) -> Option<Place>)]
pub(super) fn skips(own: &Statement) -> Option<Place> {
    match &own.action {
        Action::Continue => Some(own.place),
        Action::Block(all) => all.iter().find_map(skips),
        Action::If(_, then, other) => skips(then).or_else(|| other.as_ref().and_then(|other| skips(other))),
        Action::Switch(_, groups) => groups.iter().flat_map(|group| &group.body).find_map(skips),
        Action::Empty | Action::Express(_) | Action::Declare(_) | Action::For(..) | Action::While(..) | Action::Do(..) | Action::Return(_) | Action::Break | Action::Discard => None,
    }
}

/// 文の並びの終わり方。
///
/// # 契約
/// - 後: 文の並びの終わり方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Statement]) -> End)]
pub(super) fn ends(all: &[Statement]) -> End {
    let mut own = all.iter().map(end);
    own.find(|own| *own != End::Open).absent(Absent::NotFound, End::Open)
}
