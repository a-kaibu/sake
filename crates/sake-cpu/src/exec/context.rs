//! 一つの命令の実行が使う読み書き: オペランド、スタック、後で確定する書き込み。

use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::alu::Update;
use crate::inst::{Count, MemRef, Place, Seg, Target, Trap, Value};
use crate::state::{Cpu, Flags, Reg, Regs, Width};
use sake_isa::{Bus, MemFault};
use super::{Exit};

/// 一つの命令がメモリへ行う、ただ一度の書き込み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Store {
    pub(super) addr: u32,
    pub(super) bytes: [u8; 32],
    pub(super) len: u8,
    /// 書くバイトの印 (ビット i が 1 なら `bytes[i]` を書く)。MASKMOVDQU の他は全て 1。
    pub(super) mask: u32,
}

impl Store {
    /// 書く (印の立つバイトの続きごとに一度)。
    pub(super) fn write<B: Bus>(&self, bus: &mut B) -> Result<(), Exit> {
        let data = self.bytes.get(..usize::from(self.len)).absent(Absent::PastEnd, &self.bytes);
        if self.mask == u32::MAX {
            return bus.store(self.addr, data).map_err(Exit::Fault);
        }
        let mut at = 0usize;
        while at < data.len() {
            let selected = |i: usize| u32::try_from(i).is_ok_and(|i| self.mask.checked_shr(i).is_some_and(|bits| bits & 1 != 0));
            if !selected(at) {
                at += 1;
                continue;
            }
            let start = at;
            while at < data.len() && selected(at) {
                at += 1;
            }
            let addr = self.addr.wrapping_add(u32::clamped(start));
            bus.store(addr, data.get(start..at).absent(Absent::PastEnd, &[])).map_err(Exit::Fault)?;
        }
        Ok(())
    }

    /// `addr` へ幅 `width` の `value` (小さい順) を書く書き込み。
    pub(super) const fn value(addr: u32, width: Width, value: u32) -> Self {
        let mut bytes = [0; 32];
        let [b0, b1, b2, b3] = value.to_le_bytes();
        bytes[0] = b0;
        bytes[1] = b1;
        bytes[2] = b2;
        bytes[3] = b3;
        let len = match width {
            Width::W8 => 1,
            Width::W16 => 2,
            Width::W32 => 4,
        };
        Store { addr, bytes, len, mask: u32::MAX }
    }

    /// `data` (32 バイトまで。超えた分は書かない) を `addr` から書く。
    pub(super) fn bytes(addr: u32, data: &[u8]) -> Store {
        let mut bytes = [0; 32];
        let len = data.len().min(bytes.len());
        if let (Some(to), Some(from)) = (bytes.get_mut(..len), data.get(..len)) {
            to.copy_from_slice(from);
        }
        Store { addr, bytes, len: u8::clamped(len), mask: u32::MAX }
    }
}

/// FNSAVE・FXSAVE の像の書き込み。像は [`Store`] に入らないので、書くときに命令の前の状態から作る。
#[derive(Clone, Copy, Debug)]
pub(super) enum Saved {
    /// FNSAVE の形 `layout` の x87 の像。
    X87 {
        /// 番地。
        addr: u32,
        /// 形。
        layout: crate::inst::x87::Layout,
    },
    /// FXSAVE の像 (x87 と SSE)。
    Fx {
        /// 番地 (16 の倍数)。
        addr: u32,
    },
}

/// MMX の命令の書き込みが失敗したときにも残る、x87 から MMX の状態への移り (Intel の実機で測った振る舞い:
/// checks/x86-oracle の mmx_faults_keep_the_measured_transition)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StoreFault {
    /// TOP だけが 0 になる (MOVD m32, mm・MOVQ m64, mm・MOVNTQ)。
    Top,
    /// TOP が 0 になり、全てのレジスタが空きでなくなる (MASKMOVQ)。
    Enter,
}

/// 命令の後に起こすトラップと、書き込み。
pub(super) struct Done {
    pub(super) store: Option<Store>,
    pub(super) saved: Option<Saved>,
    pub(super) after: Option<Trap>,
    /// 書き込みが失敗したときにも残る x87 の状態の変化 (MMX の書き込みの命令だけ)。
    pub(super) fault: Option<StoreFault>,
}

impl Done {
    pub(super) const NOTHING: Done = Done { store: None, saved: None, after: None, fault: None };

    /// 書き込み `store` だけをして、後のトラップの無い完了。
    pub(super) const fn store(store: Option<Store>) -> Done {
        Done { store, saved: None, after: None, fault: None }
    }

    /// FNSAVE・FXSAVE の像の書き込み `saved` だけをして、後のトラップの無い完了。
    pub(super) const fn saved(saved: Saved) -> Done {
        Done { store: None, saved: Some(saved), after: None, fault: None }
    }
}

/// 一つの命令の実行の文脈。`old` は命令の前の状態、`next` は命令の後の状態になる写し。
pub(super) struct Ctx<'a, B> {
    pub(super) old: &'a Cpu,
    pub(super) next: Regs,
    /// x87 の命令が書く x87 の状態 (x87 の命令のときだけ写す)。写しは `step` の中にあり、文脈は指すだけにする
    /// (値で持つと、どの命令でも文脈を作って分ける度に写しの大きさの分を動かす)。
    pub(super) fpu: &'a mut Option<crate::fpu::Fpu>,
    /// SSE の命令が書く SSE の状態 (SSE の命令のときだけ写す)。`fpu` と同じく指すだけにする。
    pub(super) sse: &'a mut Option<crate::sse::Sse>,
    pub(super) bus: &'a mut B,
    pub(super) undefined: u32,
}

/// セグメントの基底を足す前の実効アドレス。
pub(crate) fn offset_of(cpu: &Regs, mem: MemRef) -> u32 {
    let base = mem.base.map(|reg| cpu.reg(reg)).absent(Absent::Omitted, 0);
    let index = mem.index.map(|(reg, scale)| cpu.reg(reg) << (scale & 3)).absent(Absent::Omitted, 0);
    base.wrapping_add(index).wrapping_add(mem.disp) & mem.addr.mask()
}

/// セグメント `seg` の基底 (平らなら 0、FS・GS はその基底)。
pub(super) const fn segment_base(cpu: &Regs, seg: Seg) -> u32 {
    match seg {
        Seg::Flat => 0,
        Seg::Fs => cpu.fs_base,
        Seg::Gs => cpu.gs_base,
    }
}

/// セグメントの基底 + 実効アドレス (2^32 で回る)。
pub(super) fn address_of(cpu: &Regs, mem: MemRef) -> u32 {
    segment_base(cpu, mem.seg).wrapping_add(offset_of(cpu, mem))
}

/// 番地 `addr` からの幅 `width` の値を読む。
#[inline]
#[flux_rs::spec(fn(&mut B, Width, u32) -> Result<u32, MemFault>)]
pub(crate) fn load_value<B: Bus>(bus: &mut B, width: Width, addr: u32) -> Result<u32, MemFault> {
    let mut bytes = [0; 4];
    let out = match width {
        Width::W8 => &mut bytes[..1],
        Width::W16 => &mut bytes[..2],
        Width::W32 => &mut bytes[..],
    };
    bus.load(addr, out)?;
    Ok(u32::from_le_bytes(bytes))
}

impl<B: Bus> Ctx<'_, B> {
    /// `addr` からの幅 `width` の値 (小さい順)。
    #[flux_rs::spec(fn(&mut Self, Width, u32) -> Result<u32, Exit>)]
    pub(super) fn load(&mut self, width: Width, addr: u32) -> Result<u32, Exit> {
        load_value(self.bus, width, addr).map_err(Exit::Fault)
    }

    /// `addr` から `N` バイトを読む。
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<[u8; N], Exit>)]
    pub(super) fn load_array<const N: usize>(&mut self, addr: u32) -> Result<[u8; N], Exit> {
        let mut bytes = [0; N];
        self.bus.load(addr, &mut bytes).map_err(Exit::Fault)?;
        Ok(bytes)
    }

    /// 命令の前の状態での、場所 `place` の幅 `width` の値。
    #[flux_rs::spec(fn(&mut Self, Width, Place) -> Result<u32, Exit>)]
    pub(super) fn read(&mut self, width: Width, place: Place) -> Result<u32, Exit> {
        match place {
            Place::Reg(reg) => Ok(self.old.part(reg)),
            Place::Mem(mem) => self.load(width, address_of(self.old, mem)),
        }
    }

    /// 即値ならその値、場所ならその幅 `width` の値。
    #[flux_rs::spec(fn(&mut Self, Width, Value) -> Result<u32, Exit>)]
    pub(super) fn value(&mut self, width: Width, value: Value) -> Result<u32, Exit> {
        match value {
            Value::Place(place) => self.read(width, place),
            Value::Imm(imm) => Ok(imm),
        }
    }

    /// 場所へ書く。レジスタなら `next` を変え、メモリなら書き込みを返す。
    #[flux_rs::spec(fn(&mut Self, Width, Place, u32) -> Option<Store>)]
    pub(super) fn write(&mut self, width: Width, place: Place, value: u32) -> Option<Store> {
        match place {
            Place::Reg(reg) => {
                self.next.set_part(reg, value);
                None
            }
            Place::Mem(mem) => Some(Store::value(address_of(self.old, mem), width, value)),
        }
    }

    /// 命令の後のフラグに `update` を適用し、未定義のビットを加えた。
    pub(super) const fn flags(&mut self, update: Update) {
        self.next.flags = update.apply(self.next.flags);
        self.undefined |= update.undefined();
    }

    /// 命令の前の CF。
    pub(super) fn carry(&self) -> bool {
        self.old.flags.any(Flags::CF)
    }

    /// スタックへ積む書き込みを作り、ESP を進める。
    #[flux_rs::spec(fn(&mut Self, u32) -> Store)]
    pub(super) const fn push(&mut self, value: u32) -> Store {
        let esp = self.next.reg(Reg::Esp).wrapping_sub(4);
        self.next.set_reg(Reg::Esp, esp);
        Store::value(esp, Width::W32, value)
    }

    /// スタックから下ろし、ESP を進める。
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Exit>)]
    pub(super) fn pop(&mut self) -> Result<u32, Exit> {
        let esp = self.next.reg(Reg::Esp);
        let value = self.load(Width::W32, esp)?;
        self.next.set_reg(Reg::Esp, esp.wrapping_add(4));
        Ok(value)
    }

    /// スタックへ `value` の下の 16 ビットを積む書き込みを作り、ESP を進める (PUSHFW)。
    ///
    /// # 契約
    /// - 後: ESP を 2 減らし、新しい ESP へ `value` の下の 16 ビットを書く書き込み @test(word_flags_push_and_pop_two_bytes)
    #[flux_rs::spec(fn(&mut Self, u32) -> Store)]
    pub(super) const fn push_word(&mut self, value: u32) -> Store {
        let esp = self.next.reg(Reg::Esp).wrapping_sub(2);
        self.next.set_reg(Reg::Esp, esp);
        Store::value(esp, Width::W16, value & 0xFFFF)
    }

    /// スタックから 16 ビットを下ろし、ESP を進める (POPFW)。
    ///
    /// # 契約
    /// - 拒む: スタックの先頭を読めなければ `Fault`
    /// - 後: スタックの先頭の 16 ビット (上は 0) を返し、ESP を 2 増やした @test(word_flags_push_and_pop_two_bytes)
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Exit>)]
    pub(super) fn pop_word(&mut self) -> Result<u32, Exit> {
        let esp = self.next.reg(Reg::Esp);
        let value = self.load(Width::W16, esp)?;
        self.next.set_reg(Reg::Esp, esp.wrapping_add(2));
        Ok(value)
    }

    /// 8 つのレジスタを一度に積む書き込みを作り、ESP を進める (PUSHAD、`narrow` なら PUSHA)。
    ///
    /// # 契約
    /// - 後: ESP を 32 (`narrow` なら 16) 減らし、新しい ESP から、命令の前の 8 つのレジスタ (`narrow` なら下の 16 ビット) を [`Reg::STACKED`] の順に並べる一つの書き込み @test(all_registers_push_and_pop_as_words) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    pub(super) fn push_all(&mut self, narrow: bool) -> Store {
        let mut bytes = [0; 32];
        let len: u8 = if narrow {
            for (chunk, reg) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(Reg::STACKED) {
                let [low, high, ..] = self.old.reg(reg).to_le_bytes();
                *chunk = [low, high];
            }
            16
        } else {
            for (chunk, reg) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(Reg::STACKED) {
                *chunk = self.old.reg(reg).to_le_bytes();
            }
            32
        };
        let esp = self.old.reg(Reg::Esp).wrapping_sub(crate::u8_to_u32(len));
        self.next.set_reg(Reg::Esp, esp);
        Store { addr: esp, bytes, len, mask: u32::MAX }
    }

    /// 8 つのレジスタを一度に下ろし、ESP を進める (POPAD、`narrow` なら POPA)。積んであった ESP は捨てる。
    ///
    /// # 契約
    /// - 拒む: スタックの 32 バイト (`narrow` なら 16 バイト) を読めなければ `Fault`
    /// - 後: ESP の他のレジスタ (`narrow` なら下の 16 ビットだけ) が、[`Reg::STACKED`] の順に並ぶスタックの値になり、ESP は 32 (`narrow` なら 16) 増えた @test(all_registers_push_and_pop_as_words) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリと CPU の状態は変えない)
    pub(super) fn pop_all(&mut self, narrow: bool) -> Result<(), Exit> {
        let esp = self.old.reg(Reg::Esp);
        let len = if narrow {
            let mut bytes = [0; 16];
            self.bus.load(esp, &mut bytes).map_err(Exit::Fault)?;
            for (chunk, reg) in bytes.as_chunks::<2>().0.iter().zip(Reg::STACKED) {
                self.next.set_part(crate::RegRef::low(Width::W16, reg), crate::u16_to_u32(u16::from_le_bytes(*chunk)));
            }
            16
        } else {
            let mut bytes = [0; 32];
            self.bus.load(esp, &mut bytes).map_err(Exit::Fault)?;
            for (chunk, reg) in bytes.as_chunks::<4>().0.iter().zip(Reg::STACKED) {
                self.next.set_reg(reg, u32::from_le_bytes(*chunk));
            }
            32
        };
        // 積んであった ESP は捨てる。
        self.next.set_reg(Reg::Esp, esp.wrapping_add(len));
        Ok(())
    }

    /// 即値の回数か、命令の前の CL (8 ビット)。
    #[flux_rs::spec(fn(&Self, Count) -> u32{v: v < 256})]
    pub(super) fn count(&self, count: Count) -> u32 {
        match count {
            Count::Imm(imm) => crate::u8_to_u32(imm),
            Count::Cl => {
                // CL は ECX の最下位のバイト。
                let [cl, ..] = self.old.reg(Reg::Ecx).to_le_bytes();
                crate::u8_to_u32(cl)
            }
        }
    }

    /// 分岐先のアドレス。
    #[flux_rs::spec(fn(&mut Self, Target) -> Result<u32, Exit>)]
    pub(super) fn target(&mut self, target: Target) -> Result<u32, Exit> {
        match target {
            Target::Direct(addr) => Ok(addr),
            Target::Indirect(place) => self.read(Width::W32, place),
        }
    }
}
