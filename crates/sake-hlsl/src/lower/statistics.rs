//! 数えた命令の区画 (STAT)。

use crate::lower::allocate::Seats;
use crate::lower::clean::walk;
use crate::lower::code::{Base, Cell, Inst, Op, Step, Target};

/// 数。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Counts {
    /// 命令。
    pub(super) all: u32,
    /// レジスタ。
    pub(super) temps: u32,
    /// 書かれた表の行。
    pub(super) table: u32,
    /// 標本ごとに動かす。
    pub(super) samples: u32,
    /// 入力と出力の宣言。
    pub(super) signature: u32,
    /// 添え字で読み書きする並びのレジスタ。
    pub(super) arrays: u32,
}

/// 命令 `own` を数える欄。
///
/// # 契約
/// - 後: 命令 `own` を数える欄 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst) -> &[usize])]
fn columns(own: &Inst) -> &'static [usize] {
    let indexed = own.array.is_some() || own.outs.iter().flatten().any(|out| matches!(out.target, Target::Array(..)));
    if indexed {
        return &[11];
    }
    if own.outs.iter().all(Option::is_some) && own.op == Op::SINCOS {
        return &[];
    }
    let read = || own.sources.iter().flatten();
    match own.op {
        Op::MOV if read().any(|cell| cell.negative) => &[4],
        Op::MOV if read().any(|cell| cell.absolute) => &[],
        Op::MOV => &[19],
        Op::MOVC => &[20],
        Op::ITOF | Op::UTOF | Op::FTOI | Op::FTOU => &[21],
        // 0 を左に置くのは、真偽への変換だけ。
        Op::NE if own.sources.first().is_some_and(|cells| cells.iter().all(|cell| cell.as_word() == Some(0))) => &[21],
        Op::FRC | Op::ROUND_NE | Op::ROUND_NI | Op::ROUND_PI | Op::ROUND_Z => &[4, 21],
        Op::SAMPLE => &[14],
        Op::SAMPLE_L | Op::LD | Op::LDMS => &[15],
        Op::SAMPLE_C | Op::SAMPLE_C_LZ => &[16],
        Op::SAMPLE_B => &[17],
        Op::SAMPLE_D => &[18],
        Op::GATHER | Op::GATHER_C | Op::GATHER_PO | Op::GATHER_PO_C => &[26],
        Op::LOD => &[27],
        Op::IADD | Op::IMAD | Op::IMAX | Op::IMIN | Op::IMUL | Op::IEQ | Op::INE | Op::IGE | Op::ILT | Op::INEG | Op::ISHL | Op::ISHR => &[5],
        Op::UDIV | Op::ULT | Op::UGE | Op::UMUL | Op::UMAX | Op::UMIN | Op::USHR | Op::AND | Op::OR | Op::XOR | Op::NOT => &[6],
        Op::ADD
        | Op::DIV
        | Op::DP2
        | Op::DP3
        | Op::DP4
        | Op::EQ
        | Op::EXP
        | Op::GE
        | Op::LOG
        | Op::LT
        | Op::MAD
        | Op::MAX
        | Op::MIN
        | Op::MUL
        | Op::NE
        | Op::RSQ
        | Op::SINCOS
        | Op::SQRT
        | Op::DERIV_X
        | Op::DERIV_Y
        | Op::DERIV_X_COARSE
        | Op::DERIV_X_FINE
        | Op::DERIV_Y_COARSE
        | Op::DERIV_Y_FINE => &[4],
        _ => &[],
    }
}

/// 条件 `test` で分かれる命令を数える欄。`cbuffer` だけを見るなら、どの頂点や画素でも同じ。
///
/// # 契約
/// - 後: 条件 `test` で分かれる命令を数える欄。`cbuffer` だけを見るなら、どの頂点や画素でも同じ @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Cell) -> usize)]
const fn fork(test: Cell) -> usize {
    match test.base {
        Base::Constant(_, _, _, None) => 7,
        Base::Constant(..) | Base::Word(_) | Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => 8,
    }
}

/// 並び `steps` の終わりまで進むことがあるか。
///
/// # 契約
/// - 後: 並び `steps` の終わりまで進むことがあるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> bool)]
fn falls(steps: &[Step]) -> bool {
    steps.last().is_none_or(|step| match step {
        Step::Return | Step::Break | Step::Continue => false,
        Step::If { then, other, .. } => falls(then) || falls(other),
        Step::Switch(_, cases) => {
            let mut left = false;
            for (_, own) in cases {
                walk(own, &mut |step| left |= matches!(step, Step::Break | Step::BreakIf(..)));
            }
            left || cases.last().is_none_or(|own| falls(&own.1)) || !cases.iter().any(|own| own.0.contains(&None))
        }
        Step::Do(_) | Step::Copy(_) | Step::Hole(_) | Step::Loop(_) | Step::BreakIf(..) | Step::Discard(..) => true,
    })
}

/// 区画の中身。
///
/// # 契約
/// - 後: 区画の中身 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &Seats, Counts, bool) -> Vec<u8>)]
pub(super) fn section(steps: &[Step], seats: &Seats, counts: Counts, modern: bool) -> Vec<u8> {
    let mut words = [0_u32; 37];
    let mut add = |at: usize| {
        if let Some(slot) = words.get_mut(at) {
            *slot = slot.saturating_add(1);
        }
    };
    let steps = match steps.split_last() {
        Some((Step::Return, rest)) if !falls(rest) => rest,
        _ => steps,
    };
    walk(steps, &mut |step| match step {
        Step::Do(own) => columns(own).iter().copied().for_each(&mut add),
        Step::Copy(copies) => {
            let mut groups: Vec<(usize, Option<usize>)> = Vec::new();
            for ((to, lane), cell) in copies {
                if cell.bare() && cell.lane().is_some_and(|from| seats.get(&from) == seats.get(&(*to, *lane))) {
                    continue;
                }
                let from = if let Base::Lane(value, _) = cell.base { Some(value) } else { None };
                if !groups.contains(&(*to, from)) {
                    groups.push((*to, from));
                    add(19);
                }
            }
        }
        Step::If { test, other, .. } => {
            add(fork(*test));
            if !other.is_empty() {
                add(7);
            }
        }
        Step::BreakIf(test, _) | Step::Switch(test, _) => add(fork(*test)),
        Step::Return | Step::Break | Step::Continue => add(7),
        Step::Loop(_) | Step::Discard(..) | Step::Hole(_) => {}
    });
    for (at, value) in [(0, counts.all), (1, counts.temps), (2, counts.table), (3, counts.signature), (10, counts.arrays), (28, counts.samples)] {
        if let Some(slot) = words.get_mut(at) {
            *slot = value;
        }
    }
    let length = if modern { 37 } else { 29 };
    words.iter().take(length).flat_map(|word| word.to_le_bytes()).collect()
}
