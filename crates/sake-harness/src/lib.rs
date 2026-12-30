//! 差分試験の共通の道具。参照実行器と、翻訳したコード (sake-wasm)・Guest SSA (sake-ssa)・実 CPU
//! (checks/x86-oracle) を比べる試験が同じものを使う。
//!
//! - 決まった種からの乱数 (SplitMix64): [`Rng`]。
//! - 試験のメモリ [`Ram`]: [`CODE`] から [`END`] の手前。[`CODE`] から [`DATA`] の手前は読み出しと
//!   実行 (`code_writable` なら書き込みも)、[`DATA`] から [`END`] の手前は読み書き。頁ごとに書き込みの
//!   世代を数え、`alias` の頁を別の頁と同じ実体の別名にできる。
//! - 命令だけを読ませるメモリ (読み書きは無い領域として失敗する): [`Code`]。
//! - 無作為な入口の状態と命令のバイト列: [`entry`]、[`instruction_bytes`]。
//! - 64 ビットの CPU の命令の列と参照実行器の実行: [`wide`] (CPU ごとの所は [`x64`]・[`arm64`])。
//! - 解読器を突き合わせるバイト列の並び: [`decoder`]。
//! - 並べて走る試験が互いを壊さない一時ディレクトリ: [`Scratch`]。

pub mod arm64;
pub mod decoder;
mod flat;
use sake_num::Clamped;
pub use self::flat::Flat;
pub mod scratch;
pub use self::scratch::Scratch;
mod sse;
pub use self::sse::{SSE_CONVERSIONS, SSE_INTEGER, sse_program};
pub mod wide;
pub mod x64;
mod x87;
pub use self::x87::{mmx_conversion_entry, mmx_conversion_program, mmx_entry, mmx_program, mmx_run, x87_entry, x87_state, x87_program};

use sake_cpu::alu::low32;
use sake_cpu::exec::{Access, Bus, Cause, MemFault};
use sake_cpu::{Cpu, Flags, Reg};
mod rng;
pub use rng::Rng;
mod ram;
pub use ram::{Alias, Ram};

/// 命令の領域の始まり。
pub const CODE: u32 = 0x1000;
/// データの領域の始まり (命令の領域の終わり)。
pub const DATA: u32 = 0x3000;
/// メモリの終わり。
pub const END: u32 = 0x7000;
/// 世代を数える頁の大きさ (2 の冪の指数)。
pub use sake_guestmem::PAGE_BITS;

/// 読み書きの種類 ([`Observed`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// 読み出し。
    Load,
    /// 書き込み。
    Store,
}

/// 読み書きのたびに `seen(種類, アドレス, 長さ, 成功したか)` を呼ぶメモリ (命令の読み出しは知らせない)。
pub struct Observed<'a, B, F> {
    /// 本物のメモリ。
    pub bus: &'a mut B,
    /// 知らせる先。
    pub seen: F,
}

impl<B: Bus, F: FnMut(Seen, u32, usize, bool)> Bus for Observed<'_, B, F> {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let done = self.bus.load(addr, out);
        (self.seen)(Seen::Load, addr, out.len(), done.is_ok());
        done
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.bus.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let done = self.bus.store(addr, data);
        (self.seen)(Seen::Store, addr, data.len(), done.is_ok());
        done
    }
}

/// `base` に置いた命令だけを読ませるメモリ。読み書きは、無い領域として失敗する。
#[derive(Clone, Copy, Debug)]
pub struct Code<'a> {
    /// 置いたアドレス。
    pub base: u32,
    /// 命令の列。
    pub bytes: &'a [u8],
}

impl Bus for Code<'_> {
    fn load(&mut self, addr: u32, _: &mut [u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Read, cause: Cause::NotPresent })
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let fault = MemFault { addr, access: Access::Execute, cause: Cause::NotPresent };
        let start = usize::try_from(addr.checked_sub(self.base).ok_or(fault)?).map_err(|_| fault)?;
        out.copy_from_slice(self.bytes.get(start..start.checked_add(out.len()).ok_or(fault)?).ok_or(fault)?);
        Ok(())
    }

    fn store(&mut self, addr: u32, _: &[u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Write, cause: Cause::NotPresent })
    }
}

/// 無作為な入口の状態: [`CODE`] から始め、レジスタはデータの領域 (`code` なら命令の辺りも) を
/// 指すことの多い値、ESP はデータの領域の上の方、DF は 1/4 の確率で立つ (`trap` なら TF も 1/16)。
pub fn entry(rng: &mut Rng, code: bool, trap: bool) -> Cpu {
    let mut cpu = Cpu::new(CODE);
    for reg in Reg::ALL {
        cpu.set_reg(reg, rng.value(code));
    }
    cpu.set_reg(Reg::Esp, DATA.wrapping_add(0x2000 | (rng.word() & 0x0FFC)));
    cpu.fs_base = rng.value(code);
    cpu.gs_base = rng.value(code);
    let tf = if trap && rng.below(16) == 0 { Flags::TF } else { 0 };
    let df = if rng.below(4) == 0 { Flags::DF } else { 0 };
    cpu.flags = Flags::from_bits((rng.word() & Flags::STATUS) | tf | df | Flags::IF);
    cpu
}

/// 接頭辞 (`prefixes` から 0 から 2 個) と、`two_byte` 回に一回の 2 バイトの命令の印 (0x0F) と、
/// 無作為な 12 バイト。解読するかどうかは呼び出し側が決める。
pub fn instruction_bytes(rng: &mut Rng, prefixes: &[u8], two_byte: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..rng.below(3) {
        let pick = usize::clamped(rng.below(u64::clamped(prefixes.len())));
        bytes.extend(prefixes.get(pick).copied());
    }
    if rng.below(two_byte) == 0 {
        bytes.push(0x0F);
    }
    for _ in 0..12 {
        bytes.push(rng.byte());
    }
    bytes
}

/// SSE の試験で XMM の欄とメモリに置く値: 0・-0・無限大・静かな NaN・信号の NaN・非正規化数・最大の有限の値・
/// 小さな整数・1/3 に近い値と、無作為なビット。`double` なら倍精度、でなければ単精度 (下位 32 ビット)。
pub fn float_bits(rng: &mut Rng, double: bool) -> u64 {
    let pick = rng.below(16);
    if double {
        let small = f64::from(i32::clamped(rng.below(41)).wrapping_sub(20));
        match pick {
            0 => 0,
            1 => 0x8000_0000_0000_0000,
            2 => 0x7FF0_0000_0000_0000,
            3 => 0xFFF0_0000_0000_0000,
            4 => 0x7FF8_0000_0000_0001,
            5 => 0x7FF0_0000_0000_0001,
            6 => rng.next() & 0x000F_FFFF_FFFF_FFFF,
            7 => 0x7FEF_FFFF_FFFF_FFFF,
            8 => 0x0010_0000_0000_0000,
            9 => 0x3FD5_5555_5555_5555,
            // 整数への変換の範囲の境 (2^31 - 0.5、2^31、-2^31 - 0.5、-2^31 - 1)。
            10 => [0x41DF_FFFF_FFE0_0000, 0x41E0_0000_0000_0000, 0xC1E0_0000_0010_0000, 0xC1E0_0000_0020_0000].get(usize::clamped(rng.below(4))).copied().unwrap_or(0),
            11 | 12 => small.to_bits(),
            _ => rng.next(),
        }
    } else {
        let small = f32::from(i16::clamped(rng.below(41)).wrapping_sub(20));
        u64::from(match pick {
            0 => 0,
            1 => 0x8000_0000,
            2 => 0x7F80_0000,
            3 => 0xFF80_0000,
            4 => 0x7FC0_0001,
            5 => 0x7F80_0001,
            6 => rng.word() & 0x007F_FFFF,
            7 => 0x7F7F_FFFF,
            8 => 0x0080_0000,
            9 => 0x3EAA_AAAB,
            // 整数への変換の範囲の境 (2^31、-2^31、2^31 より小さい最大の値、-2^31 より小さい値)。
            10 => [0x4F00_0000, 0xCF00_0000, 0x4EFF_FFFF, 0xCF00_0001].get(usize::clamped(rng.below(4))).copied().unwrap_or(0),
            11 | 12 => small.to_bits(),
            _ => rng.word(),
        })
    }
}

/// SSE の試験の入口の状態: `ram` の命令の領域の初めに `code` を置き、[`entry`] の状態とデータの領域の無作為な
/// 値に加えて、XMM の欄を [`float_bits`] の値に、EBX をデータの領域 (頁の境と終わりの近くを
/// 含む) に、MXCSR を多くは全ての例外を隠した値 (精度のフラグが立つことが多い)、ときどき無作為な隠し・丸め・FTZ・DAZ に
/// する。
///
/// データの領域の一部にも [`float_bits`] の値を置く。
pub fn sse_entry(rng: &mut Rng, ram: &mut Ram, code: &[u8]) -> Cpu {
    let mut cpu = float_entry(rng, ram, code, 0x80, 15);
    for xmm in 0u8..8 {
        let double = rng.chance();
        let mut value = 0u128;
        for lane in 0..(if double { 2u32 } else { 4 }) {
            let bits = u128::from(float_bits(rng, double));
            value |= bits << lane.wrapping_mul(if double { 64 } else { 32 });
        }
        cpu.sse.set_xmm(xmm, value);
    }
    let control = if rng.below(4) == 0 {
        (rng.word() & 0xFF80) | (rng.word() & 0x3F)
    } else {
        0x1F80 | if rng.below(4) == 0 { rng.word() & 0x3F } else { 0x20 }
    };
    let [low, high, _, _] = control.to_le_bytes();
    cpu.sse.set_mxcsr_bits(u16::from_le_bytes([low, high]));
    fill_near_ebx(rng, ram, &cpu, |rng| {
        let double = rng.below(3) != 0;
        float_bits(rng, double)
    });
    cpu
}

/// 別名の頁への書き込みを挟んだ同じ番地の二つの読み出し: `mov eax, [load]`、`mov [store], ecx`、`mov edx, [load]`
/// (`store` を `load` の頁の別名の頁に置くと、二度目の読み出しが書いた値を返す)。
///
/// # 契約
/// - 後: 三つの命令の 17 バイト @test(a_store_through_an_alias_is_seen_by_the_next_load) @test(a_load_after_a_store_through_an_alias_sees_the_store_in_optimized_blocks)
#[must_use]
pub fn aliased_loads(load: u32, store: u32) -> Vec<u8> {
    let (load, store) = (load.to_le_bytes(), store.to_le_bytes());
    [[0xA1].as_slice(), &load, &[0x89, 0x0D], &store, &[0x8B, 0x15], &load].concat()
}

/// 命令の列 `code` の後に、列の先頭へ戻る短い分岐 (`jmp rel8`) を足した列 (同じ命令を何周もして、最適化の段の周の繰り返しを
/// 通る)。
///
/// # 契約
/// - 後: `code` の後に先頭へ戻る `jmp rel8` (列が長すぎれば自分へ戻る分岐) @test(x87_blocks_use_only_counted_operators) @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
#[must_use]
pub fn looping(mut code: Vec<u8>) -> Vec<u8> {
    let back = code.len().checked_add(2).and_then(|len| i8::try_from(len).ok()).map_or(0xFE, |len| len.wrapping_neg().to_le_bytes()[0]);
    code.extend([0xEB, back]);
    code
}

/// 浮動小数点の試験の入口の共通の部分: `ram` の命令の領域の初めに `code` を置き、[`entry`] の状態とデータの領域の
/// 無作為な値にして、EBX をデータの領域 (終わりの `end_gap` バイト手前・頁の境の手前・中ほど) に、4 回に 1 回は
/// `misalign` との積で揃えない番地にする。
///
/// # 契約
/// - 後: 命令の領域の初めが `code` で、EBX がデータの領域を指す入口の状態 @test(x87_blocks_match_the_reference) @test(sse_blocks_match_the_reference)
pub(crate) fn float_entry(rng: &mut Rng, ram: &mut Ram, code: &[u8], end_gap: u32, misalign: u32) -> Cpu {
    if let Some(slot) = ram.bytes.get_mut(..code.len()) {
        slot.copy_from_slice(code);
    }
    let mut cpu = entry(rng, false, false);
    ram.randomize_data(rng);
    let base = match rng.below(4) {
        0 => END.wrapping_sub(end_gap),
        1 => DATA.wrapping_add(0x1000).wrapping_sub(0x80),
        _ => DATA.wrapping_add(0x100).wrapping_add(rng.word() & 0x0FF0),
    };
    cpu.set_reg(Reg::Ebx, base.wrapping_add(if rng.below(4) == 0 { rng.word() & misalign } else { 0 }));
    cpu
}

/// `[EBX - 128, EBX + 128)` のデータの領域の 8 バイトごとに `bits` の値を置く。
///
/// # 契約
/// - 後: EBX の前後 128 バイトのうちデータの領域に収まる 8 バイトごとに `bits` の値 @test(x87_blocks_match_the_reference) @test(sse_blocks_match_the_reference)
pub(crate) fn fill_near_ebx(rng: &mut Rng, ram: &mut Ram, cpu: &Cpu, mut bits: impl FnMut(&mut Rng) -> u64) {
    for at in (0..0x100u32).step_by(8) {
        let addr = cpu.reg(Reg::Ebx).wrapping_sub(0x80).wrapping_add(at);
        let Some(offset) = addr.checked_sub(CODE).and_then(|offset| usize::try_from(offset).ok()) else { continue };
        if addr < DATA || addr.wrapping_add(8) > END {
            continue;
        }
        let value = bits(rng);
        if let Some(slot) = ram.bytes.get_mut(offset..offset.wrapping_add(8)) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
}
