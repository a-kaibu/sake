//! メモリに触れる命令の実行: 番地と値を全て求め、読み、最後に一度だけ書いてから、レジスタを変える。

use crate::alu::extend;
use crate::bits::{low64, sign_extend, wide128};
use crate::exec::{Exit, Trap, load_data, store_data};
use crate::inst::{Address, AtomicOp, MemSize, Memory, Pair, Widen, Writeback};
use crate::state::{Cpu, Gpr, Reservation, Size, Span};
use sake_isa::{Addr64, Bus};

/// メモリに触れる命令を実行する (PC は変えない)。
///
/// # 契約
/// - 拒む: 読み書きできなければ `Fault`、番地が整列していなければ `Trap`
/// - 後: 命令の状態の変化
/// - 変える: cpu, bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
#[flux_rs::spec(fn(&mut Cpu, &mut B, Memory) -> Result<(), Exit>)]
pub(super) fn execute<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, inst: Memory) -> Result<(), Exit> {
    match inst {
        Memory::Load { size, widen, rt, at } => {
            let at = resolve(cpu, at)?;
            let value = load(bus, at.access, size.span())?;
            at.write_back(cpu);
            cpu.set(rt, Size::X, widened(widen, size.span(), low64(value)));
        }
        Memory::Store { size, rt, at } => {
            let at = resolve(cpu, at)?;
            store(bus, at.access, size.span(), wide128(cpu.get(rt)))?;
            at.write_back(cpu);
        }
        Memory::LoadPair { size, widen, rt, rt2, at } => {
            let at = resolve(cpu, at)?;
            let (low, high) = split(size, load(bus, at.access, pair_span(size))?);
            at.write_back(cpu);
            cpu.set(rt, Size::X, widened(widen, one_span(size), low));
            cpu.set(rt2, Size::X, widened(widen, one_span(size), high));
        }
        Memory::StorePair { size, rt, rt2, at } => {
            let at = resolve(cpu, at)?;
            store(bus, at.access, pair_span(size), join(size, cpu.get(rt), cpu.get(rt2)))?;
            at.write_back(cpu);
        }
        Memory::LoadAcquire { size, rt, rn } => {
            let at = aligned(cpu, rn, size.span())?;
            let value = load(bus, at, size.span())?;
            cpu.set(rt, Size::X, low64(value));
        }
        Memory::StoreRelease { size, rt, rn } => {
            let at = aligned(cpu, rn, size.span())?;
            store(bus, at, size.span(), wide128(cpu.get(rt)))?;
        }
        Memory::LoadExclusive { size, order: _, rt, rn } => {
            let value = load_exclusive(cpu, bus, rn, size.span())?;
            cpu.set(rt, Size::X, low64(value));
        }
        Memory::LoadExclusivePair { size, order: _, rt, rt2, rn } => {
            let (low, high) = split(size, load_exclusive(cpu, bus, rn, pair_span(size))?);
            cpu.set(rt, Size::X, low);
            cpu.set(rt2, Size::X, high);
        }
        Memory::StoreExclusive { size, order: _, rs, rt, rn } => {
            store_exclusive(cpu, bus, rs, rn, size.span(), wide128(cpu.get(rt)))?;
        }
        Memory::StoreExclusivePair { size, order: _, rs, rt, rt2, rn } => {
            store_exclusive(cpu, bus, rs, rn, pair_span(size), join(size, cpu.get(rt), cpu.get(rt2)))?;
        }
        Memory::Atomic { op, size, order: _, rs, rt, rn } => {
            let at = aligned(cpu, rn, size.span())?;
            let old = low64(load(bus, at, size.span())?);
            store(bus, at, size.span(), wide128(combine(op, size, old, cpu.get(rs))))?;
            cpu.set(rt, Size::X, old);
        }
        Memory::CompareSwap { size, order: _, rs, rt, rn } => {
            let at = aligned(cpu, rn, size.span())?;
            let old = compare_swap(bus, at, size.span(), wide128(cpu.get(rs)), wide128(cpu.get(rt)))?;
            cpu.set(rs, Size::X, low64(old));
        }
        Memory::CompareSwapPair { size, order: _, rs, rt, rn } => {
            let at = aligned(cpu, rn, pair_span(size))?;
            let old = compare_swap(bus, at, pair_span(size), pair_value(cpu, size, rs), pair_value(cpu, size, rt))?;
            let (low, high) = split(size, old);
            cpu.set(rs.low, Size::X, low);
            cpu.set(rs.high, Size::X, high);
        }
    }
    Ok(())
}

/// 求めた番地と、命令が成功した後に基底へ書く値。
#[derive(Clone, Copy)]
pub(super) struct Resolved {
    /// 触れる番地。
    pub(super) access: Addr64,
    /// 書き戻す基底と値。
    base: Option<(Gpr, u64)>,
}

impl Resolved {
    /// 書き戻す形なら、基底のレジスタを変える。
    ///
    /// # 契約
    /// - 後: 書き戻す形なら基底がずらした番地
    /// - 変える: cpu
    pub(super) fn write_back(self, cpu: &mut Cpu) {
        if let Some((rn, value)) = self.base {
            cpu.set(rn, Size::X, value);
        }
    }
}

/// 番地を求める。
///
/// # 契約
/// - 拒む: 基底が SP で 16 の倍数でなければ `StackAlignment`
/// - 後: 触れる番地 (2^64 で回る) と、書き戻す値
#[flux_rs::spec(fn(&Cpu, Address) -> Result<Resolved, Exit>)]
pub(super) fn resolve(cpu: &Cpu, at: Address) -> Result<Resolved, Exit> {
    match at {
        Address::Literal(offset) => Ok(Resolved { access: Addr64::new(cpu.pc.wrapping_add(offset)), base: None }),
        Address::Index { rn, rm, extend: kind, amount } => {
            let access = base(cpu, rn)?.wrapping_add(extend(kind, cpu.get(rm), amount));
            Ok(Resolved { access, base: None })
        }
        Address::AfterIndex { rn, rm } => {
            let access = base(cpu, rn)?;
            Ok(Resolved { access, base: Some((rn, access.wrapping_add(cpu.get(rm)).get())) })
        }
        Address::Offset { rn, offset, writeback } => {
            let start = base(cpu, rn)?;
            let moved = start.wrapping_add(offset);
            Ok(match writeback {
                Writeback::None => Resolved { access: moved, base: None },
                Writeback::Before => Resolved { access: moved, base: Some((rn, moved.get())) },
                Writeback::After => Resolved { access: start, base: Some((rn, moved.get())) },
            })
        }
    }
}

/// 基底のレジスタの番地。
///
/// # 契約
/// - 拒む: SP で 16 の倍数でなければ `StackAlignment`
/// - 後: レジスタの値の番地
#[flux_rs::spec(fn(&Cpu, Gpr) -> Result<Addr64, Exit>)]
fn base(cpu: &Cpu, rn: Gpr) -> Result<Addr64, Exit> {
    let at = cpu.get(rn);
    if rn == Gpr::Sp && !at.is_multiple_of(16) {
        return Err(Exit::Trap(Trap::StackAlignment));
    }
    Ok(Addr64::new(at))
}

/// 大きさの倍数でなければならないアクセスの番地。
///
/// # 契約
/// - 拒む: SP で 16 の倍数でなければ `StackAlignment`、`span` の倍数でなければ `DataAlignment`
/// - 後: レジスタの値の番地
#[flux_rs::spec(fn(&Cpu, Gpr, Span) -> Result<Addr64, Exit>)]
fn aligned(cpu: &Cpu, rn: Gpr, span: Span) -> Result<Addr64, Exit> {
    let at = base(cpu, rn)?;
    if !at.get().is_multiple_of(span.bytes()) {
        return Err(Exit::Trap(Trap::DataAlignment(at)));
    }
    Ok(at)
}

/// `N` バイトを読む。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`
/// - 後: `at` からの `N` バイト
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: バイト数は型の引数 N が決め、番地は全ての値
#[flux_rs::spec(fn(&mut B, Addr64) -> Result<[u8; N], Exit>)]
fn load_array<B: Bus<Addr64>, const N: usize>(bus: &mut B, at: Addr64) -> Result<[u8; N], Exit> {
    let mut out = [0; N];
    load_data(bus, at, &mut out).map_err(Exit::Fault)?;
    Ok(out)
}

/// 読む (小さい順)。
///
/// # 契約
/// - 拒む: 読めなければ `Fault`
/// - 後: `at` からの値。上は 0
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 値はビットの並びで、番地は全ての値
#[flux_rs::spec(fn(&mut B, Addr64, Span) -> Result<u128, Exit>)]
pub(super) fn load<B: Bus<Addr64>>(bus: &mut B, at: Addr64, span: Span) -> Result<u128, Exit> {
    Ok(match span {
        Span::B1 => u128::from(u8::from_le_bytes(load_array(bus, at)?)),
        Span::B2 => u128::from(u16::from_le_bytes(load_array(bus, at)?)),
        Span::B4 => u128::from(u32::from_le_bytes(load_array(bus, at)?)),
        Span::B8 => u128::from(u64::from_le_bytes(load_array(bus, at)?)),
        Span::B16 => u128::from_le_bytes(load_array(bus, at)?),
    })
}

/// 書く (小さい順)。
///
/// # 契約
/// - 拒む: 書けなければ `Fault`
/// - 後: `at` から `value` の下位を書いた
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 値はビットの並びで、番地は全ての値
#[flux_rs::spec(fn(&mut B, Addr64, Span, u128) -> Result<(), Exit>)]
pub(super) fn store<B: Bus<Addr64>>(bus: &mut B, at: Addr64, span: Span, value: u128) -> Result<(), Exit> {
    let [b0, b1, b2, b3, ..] = value.to_le_bytes();
    match span {
        Span::B1 => store_data(bus, at, &[b0]),
        Span::B2 => store_data(bus, at, &[b0, b1]),
        Span::B4 => store_data(bus, at, &[b0, b1, b2, b3]),
        Span::B8 => store_data(bus, at, &low64(value).to_le_bytes()),
        Span::B16 => store_data(bus, at, &value.to_le_bytes()),
    }
    .map_err(Exit::Fault)
}

/// 一つのレジスタの幅の大きさ。
///
/// # 契約
/// - 後: W なら 4 バイト、X なら 8 バイト
#[flux_rs::spec(fn(Size) -> Span)]
const fn one_span(size: Size) -> Span {
    match size {
        Size::W => Span::B4,
        Size::X => Span::B8,
    }
}

/// 二つのレジスタの幅の大きさ。
///
/// # 契約
/// - 後: W なら 8 バイト、X なら 16 バイト
#[flux_rs::spec(fn(Size) -> Span)]
const fn pair_span(size: Size) -> Span {
    match size {
        Size::W => Span::B8,
        Size::X => Span::B16,
    }
}

/// 続く二つの値を一つにつなぐ。
///
/// # 契約
/// - 後: 下が `low`、上が `high` の、幅 `size` の二つ分の値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Size, u64, u64) -> u128)]
const fn join(size: Size, low: u64, high: u64) -> u128 {
    wide128(size.cut(low)) | wide128(size.cut(high)).wrapping_shl(size.bits())
}

/// つないだ値を二つに分ける。
///
/// # 契約
/// - 後: 下と上の、幅 `size` の値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Size, u128) -> (u64, u64))]
const fn split(size: Size, value: u128) -> (u64, u64) {
    (size.cut(low64(value)), size.cut(low64(value.wrapping_shr(size.bits()))))
}

/// 組のレジスタの値をつなぐ。
///
/// # 契約
/// - 後: 番地の小さい側が下の値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&Cpu, Size, Pair) -> u128)]
fn pair_value(cpu: &Cpu, size: Size, pair: Pair) -> u128 {
    join(size, cpu.get(pair.low), cpu.get(pair.high))
}

/// 読んだ値をレジスタの幅へ広げる。
///
/// # 契約
/// - 後: 下位の `span` を `widen` の仕方で広げた値
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Widen, Span, u64) -> u64)]
const fn widened(widen: Widen, span: Span, value: u64) -> u64 {
    match widen {
        Widen::Zero => value,
        Widen::Sign(size) => size.cut(match span {
            Span::B1 => sign_extend(value, 8),
            Span::B2 => sign_extend(value, 16),
            Span::B4 => sign_extend(value, 32),
            Span::B8 | Span::B16 => value,
        }),
    }
}

/// 一つの単位としての演算の、書く値。
///
/// # 契約
/// - 後: メモリの値 `old` と `operand` を幅 `size` で演算した値 (幅の外のビットは決めない)
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(AtomicOp, MemSize, u64, u64) -> u64)]
const fn combine(op: AtomicOp, size: MemSize, old: u64, operand: u64) -> u64 {
    // 大小は、値を 64 ビットの一番上へ寄せて比べる。
    let unused = match size {
        MemSize::B1 => 56,
        MemSize::B2 => 48,
        MemSize::B4 => 32,
        MemSize::B8 => 0,
    };
    let (a, b) = (old.wrapping_shl(unused), operand.wrapping_shl(unused));
    let (signed_a, signed_b) = (a.cast_signed(), b.cast_signed());
    match op {
        AtomicOp::Add => old.wrapping_add(operand),
        AtomicOp::Clear => old & !operand,
        AtomicOp::Xor => old ^ operand,
        AtomicOp::Set => old | operand,
        AtomicOp::SignedMax => if signed_a > signed_b { old } else { operand },
        AtomicOp::SignedMin => if signed_a > signed_b { operand } else { old },
        AtomicOp::UnsignedMax => if a > b { old } else { operand },
        AtomicOp::UnsignedMin => if a > b { operand } else { old },
        AtomicOp::Swap => operand,
    }
}

/// 値が `expected` と等しければ `new` を書き、元の値を返す。
///
/// 等しくなくても元の値を書き戻す。実機は、値を比べる前に書く権限を確かめるからである。
///
/// # 契約
/// - 拒む: 読み書きできなければ `Fault`
/// - 後: 元の値。`expected` の下位の `span` と等しければ、メモリは `new`
/// - 変える: bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 値と番地はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&mut B, Addr64, Span, u128, u128) -> Result<u128, Exit>)]
fn compare_swap<B: Bus<Addr64>>(bus: &mut B, at: Addr64, span: Span, expected: u128, new: u128) -> Result<u128, Exit> {
    let old = load(bus, at, span)?;
    store(bus, at, span, if old == span.cut(expected) { new } else { old })?;
    Ok(old)
}

/// 読んで、排他の印をつける。
///
/// # 契約
/// - 拒む: 整列していなければ `Trap`、読めなければ `Fault`
/// - 後: 読んだ値。印は、読んだ番地と大きさ
/// - 変える: cpu, bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
///
/// 篩型で絞らない: 値と番地はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&mut Cpu, &mut B, Gpr, Span) -> Result<u128, Exit>)]
fn load_exclusive<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, rn: Gpr, span: Span) -> Result<u128, Exit> {
    let at = aligned(cpu, rn, span)?;
    let value = load(bus, at, span)?;
    cpu.reservation = Some(Reservation { addr: at.get(), span });
    Ok(value)
}

/// 同じ番地と大きさの排他の印が残っていれば書く。
///
/// # 契約
/// - 拒む: 整列していなければ `Trap`、印が残っていて書けなければ `Fault`
/// - 後: 書いたら `rs` が 0、印が無くて書かなければ 1。印は消える
/// - 変える: cpu, bus
/// - 失敗: 変えうる bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
///
/// 篩型で絞らない: 値と番地はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(&mut Cpu, &mut B, Gpr, Gpr, Span, u128) -> Result<(), Exit>)]
fn store_exclusive<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, rs: Gpr, rn: Gpr, span: Span, value: u128) -> Result<(), Exit> {
    let at = aligned(cpu, rn, span)?;
    let held = cpu.reservation == Some(Reservation { addr: at.get(), span });
    if held {
        store(bus, at, span, value)?;
    }
    cpu.reservation = None;
    cpu.set(rs, Size::W, u64::from(!held));
    Ok(())
}
