//! 要素を動かす命令と即値の命令の実行。失敗しない。

use super::vector::{build, joined};
use crate::bits::sign_extend;
use crate::inst::{Arrange, Lane, Permute, Shape};
use crate::simd::{get, put, splat};
use crate::state::{Cpu, Size, Vreg};

/// 命令を実行する (PC は変えない)。
///
/// # 契約
/// - 後: 書き込み先が命令の結果
/// - 変える: cpu
#[flux_rs::spec(fn(&mut Cpu, Arrange))]
pub(super) fn execute(cpu: &mut Cpu, inst: Arrange) {
    let (rd, value) = match inst {
        Arrange::Reverse { within, shape, rd, rn } => {
            let n = cpu.vector(rn);
            // 塊の中の要素の番号を逆にする。塊の要素の数は 2 の冪なので、番号の下位のビットの反転になる。
            let last = match within.bits().checked_div(shape.lane.bits()) {
                Some(count) => count.wrapping_sub(1),
                None => 0,
            };
            (rd, build(shape, |index| get(n, shape.lane, index ^ last)))
        }
        Arrange::Permute { op, shape, rd, rn, rm } => (rd, permute(op, shape, cpu.vector(rn), cpu.vector(rm))),
        Arrange::Extract { from, shape, rd, rn, rm } => {
            let (n, m) = (cpu.vector(rn), cpu.vector(rm));
            (rd, build(shape, |index| joined(shape, n, m, index.wrapping_add(from))))
        }
        Arrange::Table { registers, keep, shape, rd, rn, rm } => {
            let (d, m) = (cpu.vector(rd), cpu.vector(rm));
            let value = build(shape, |index| {
                let wanted = get(m, shape.lane, index);
                table(cpu, registers, rn, wanted).unwrap_or_else(|| if keep { get(d, shape.lane, index) } else { 0 })
            });
            (rd, value)
        }
        Arrange::Duplicate { shape, rd, rn, index } => {
            (rd, cut(shape, splat(shape.lane, get(cpu.vector(rn), shape.lane, index))))
        }
        Arrange::FromGpr { shape, rd, rn } => (rd, cut(shape, splat(shape.lane, cpu.get(rn)))),
        Arrange::InsertGpr { lane, index, rd, rn } => (rd, put(cpu.vector(rd), lane, index, cpu.get(rn))),
        Arrange::InsertLane { lane, index, rd, rn, from } => {
            (rd, put(cpu.vector(rd), lane, index, get(cpu.vector(rn), lane, from)))
        }
        Arrange::Immediate { value, rd } => (rd, value),
        Arrange::LogicImmediate { clear, value, shape, rd } => {
            let d = cpu.vector(rd);
            (rd, cut(shape, if clear { d & !value } else { d | value }))
        }
        Arrange::ToGpr { sign, lane, index, rd, rn } => {
            let value = get(cpu.vector(rn), lane, index);
            match sign {
                Some(size) => cpu.set(rd, size, sign_extend(value, lane.bits())),
                None => cpu.set(rd, Size::X, value),
            }
            return;
        }
    };
    cpu.set_vector(rd, value);
}

/// `shape` の外の上のビットを 0 にする。
///
/// # 契約
/// - 後: 要素の幅と数の積より上のビットが 0 の値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Shape, u128) -> u128)]
fn cut(shape: Shape, value: u128) -> u128 {
    build(shape, |index| get(value, shape.lane, index))
}

/// 要素の並べ替え。
///
/// # 契約
/// - 後: 並べ替えた値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Permute, Shape, u128, u128) -> u128)]
fn permute(op: Permute, shape: Shape, n: u128, m: u128) -> u128 {
    build(shape, |index| {
        let first = index & 1 == 0;
        match op {
            Permute::Zip { high } => {
                let start = if high { shape.count.wrapping_shr(1) } else { 0 };
                get(if first { n } else { m }, shape.lane, start.wrapping_add(index.wrapping_shr(1)))
            }
            Permute::Unzip { odd } => joined(shape, n, m, index.wrapping_mul(2).wrapping_add(u32::from(odd))),
            Permute::Transpose { odd } => get(if first { n } else { m }, shape.lane, (index & !1).wrapping_add(u32::from(odd))),
        }
    })
}

/// 続くレジスタ `registers` 個を並べた表の、`wanted` 番目のバイト。
///
/// # 契約
/// - 拒む: 表の外なら `None`
/// - 後: 表のバイト
///
/// 篩型で絞らない: 番号はどの値もありうる
#[flux_rs::spec(fn(&Cpu, u32, Vreg, u64) -> Option<u64>)]
fn table(cpu: &Cpu, registers: u32, first: Vreg, wanted: u64) -> Option<u64> {
    let wanted = u32::try_from(wanted).ok()?;
    let register = wanted.wrapping_shr(4);
    if register >= registers {
        return None;
    }
    Some(get(cpu.vector(first.after(register)), Lane::B, wanted % 16))
}
