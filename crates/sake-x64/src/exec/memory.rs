//! 番地の計算、正準の番地の確かめ、書き込みの控え。

use sake_isa::{Access, Addr64, Bus};
use sake_num::{Absent, OrAbsent as _};

use super::{Exit, Store};
use crate::inst::{Base, MemRef, Seg, Trap};
use crate::state::{Cpu, Reg, Width, canonical, Core};

/// 命令がメモリに触れる範囲の種類 (正準でない番地の例外を決める)。
#[derive(Clone, Copy)]
pub(super) enum Segment {
    /// データ (#GP)。
    Data,
    /// スタック (#SS)。
    Stack,
}

/// `addr` から `len` バイトが全て正準の番地にあることを確かめる。
pub(super) fn reach(addr: u64, len: u8, segment: Segment) -> Result<Addr64, Exit> {
    let last = addr.wrapping_add(u64::from(len)).wrapping_sub(1);
    if canonical(addr) && canonical(last) {
        return Ok(Addr64::new(addr));
    }
    Err(Exit::Trap(match segment {
        Segment::Data => Trap::Protection,
        Segment::Stack => Trap::Stack,
    }))
}

/// `at` からの `bytes` のバイトを読み、`access` が書き込みなら同じ値を書いて、ページごとに順に触れられることを確かめる。
///
/// # 契約
/// - 前: `at` から `bytes` の長さ (1 ページまで) が全て正準の番地にある @caller
/// - 拒む: 触れられなければ、触れられない最初のページの `Fault`
/// - 後: `bytes` は読んだ値。ゲストのメモリの中身は変わらない @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる bus — 前のページの分は読み終えている。Bus の実装は失敗の理由を控えてよい
#[flux_rs::spec(fn(&mut B, Addr64, &mut [u8], Access) -> Result<(), Exit>)]
pub(super) fn touch<B: Bus<Addr64>>(bus: &mut B, at: Addr64, bytes: &mut [u8], access: Access) -> Result<(), Exit> {
    let start = at.get();
    // このページに残るバイト数。
    let [low, high, ..] = start.to_le_bytes();
    let left = usize::from((u16::from_le_bytes([low, high]) & 0xFFF) ^ 0xFFF).saturating_add(1);
    let len = bytes.len();
    let (near, far) = bytes.split_at_mut(left.min(len));
    for (at, part) in [(start, near), ((start | 0xFFF).wrapping_add(1), far)] {
        if part.is_empty() {
            continue;
        }
        let at = Addr64::new(at);
        let write = access == Access::Write;
        bus.load(at, part).map_err(|fault| Exit::Fault(if write { fault.of_update() } else { fault }))?;
        if write {
            bus.store(at, part).map_err(Exit::Fault)?;
        }
    }
    Ok(())
}

/// 番地の計算が読む汎用レジスタ。
pub(super) trait Registers {
    fn value(&self, reg: Reg) -> u64;
}

impl Registers for Cpu {
    fn value(&self, reg: Reg) -> u64 {
        self.reg(reg)
    }
}

impl Registers for Core {
    fn value(&self, reg: Reg) -> u64 {
        self.reg(reg)
    }
}

/// 命令が書いた後の汎用レジスタと RIP (`next`) で求める、メモリのオペランドの `len` バイトの番地。基底は `cpu` のもの。
pub(super) fn address_after(cpu: &Cpu, next: &Core, mem: MemRef, len: u8) -> Result<Addr64, Exit> {
    reach(segment_base(cpu, mem.seg).wrapping_add(offset_of(next, next.rip, mem)), len, segment_of(mem))
}

/// セグメントの基底を足す前の実効アドレス。
pub(super) fn offset_of(cpu: &impl Registers, next: u64, mem: MemRef) -> u64 {
    let base = match mem.base {
        Base::None => 0,
        Base::Reg(reg) => cpu.value(reg),
        Base::Rip => next,
    };
    let index = mem.index.map(|(reg, scale)| cpu.value(reg).wrapping_shl(u32::from(scale))).absent(Absent::Omitted, 0);
    base.wrapping_add(index).wrapping_add(mem.disp) & mem.addr.width().mask()
}

/// セグメント `seg` の基底 (平らなら 0、FS・GS はその基底)。
pub(super) const fn segment_base(cpu: &Cpu, seg: Seg) -> u64 {
    match seg {
        Seg::Flat => 0,
        Seg::Fs => cpu.fs_base,
        Seg::Gs => cpu.gs_base,
    }
}

/// 正準かを確かめる前の、メモリのオペランドの番地。
pub(super) fn linear(cpu: &Cpu, next: u64, mem: MemRef) -> u64 {
    segment_base(cpu, mem.seg).wrapping_add(offset_of(cpu, next, mem))
}

/// メモリのオペランドの `len` バイトの番地。
pub(super) fn address_of(cpu: &Cpu, next: u64, mem: MemRef, len: u8) -> Result<Addr64, Exit> {
    reach(linear(cpu, next, mem), len, segment_of(mem))
}

/// FS・GS を付けずに RSP・RBP を基準にしていればスタック、でなければデータ。
pub(super) const fn segment_of(mem: MemRef) -> Segment {
    match (mem.seg, mem.base) {
        (Seg::Flat, Base::Reg(Reg::Rsp | Reg::Rbp)) => Segment::Stack,
        _ => Segment::Data,
    }
}

impl Store {
    /// `addr` へ幅 `width` の `value` (小さい順) を書く書き込み。
    pub(super) fn value(addr: Addr64, width: Width, value: u64) -> Store {
        Store::wide(addr, u128::from(value), width.bytes())
    }

    /// `addr` へ `value` の下の `len` バイト (小さい順) を書く書き込み。
    pub(super) fn wide(addr: Addr64, value: u128, len: u8) -> Store {
        let mut bytes = [0; 32];
        bytes.iter_mut().zip(value.to_le_bytes()).for_each(|(to, from)| *to = from);
        Store { addr, bytes, len: usize::from(len) }
    }

    /// `addr` へ `value` の先頭の `len` バイトを書く書き込み (VEX の移動)。
    pub(super) fn vector(addr: Addr64, value: [u8; 32], len: u8) -> Store {
        Store { addr, bytes: value, len: usize::from(len) }
    }

    /// `addr` から `bytes` の先頭の `len` バイトを書いた。
    pub(super) fn write<B: Bus<Addr64>>(&self, bus: &mut B) -> Result<(), Exit> {
        bus.store(self.addr, self.bytes.get(..self.len).absent(Absent::PastEnd, &self.bytes)).map_err(Exit::Fault)
    }
}
