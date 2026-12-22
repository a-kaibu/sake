//! 差分試験の共通の道具。参照実行器と、翻訳したコード (sake-wasm)・Guest SSA (sake-ssa)・実 CPU
//! (checks/x86-oracle) を比べる試験が同じものを使う。
//!
//! - 決まった種からの乱数 (SplitMix64): [`Rng`]。
//! - 試験のメモリ [`Ram`]: [`CODE`] から [`END`] の手前。[`CODE`] から [`DATA`] の手前は読み出しと
//!   実行 (`code_writable` なら書き込みも)、[`DATA`] から [`END`] の手前は読み書き。頁ごとに書き込みの
//!   世代を数え、`alias` の頁を別の頁と同じ実体の別名にできる。
//! - 命令だけを読ませるメモリ (読み書きは無い領域として失敗する): [`Code`]。
//! - 無作為な入口の状態と命令のバイト列: [`entry`]、[`instruction_bytes`]。
//! - 並べて走る試験が互いを壊さない一時ディレクトリ: [`Scratch`]。

pub mod scratch;
pub use self::scratch::Scratch;
mod x87;
pub use self::x87::{mmx_program, x87_entry, x87_program};

use sake_cpu::alu::low32;
use sake_cpu::exec::{Access, Bus, Cause, MemFault};
use sake_cpu::{Cpu, Flags, Reg};

/// 命令の領域の始まり。
pub const CODE: u32 = 0x1000;
/// データの領域の始まり (命令の領域の終わり)。
pub const DATA: u32 = 0x3000;
/// メモリの終わり。
pub const END: u32 = 0x7000;
/// 世代を数える頁の大きさ (2 の冪の指数)。
pub use sake_guestmem::PAGE_BITS;

/// 決まった種からの乱数 (SplitMix64)。
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    /// 種 `seed` からの乱数。
    #[must_use]
    pub const fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    /// 次の 64 ビット。
    pub const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `0..n` の値 (`n` が 0 なら 0)。
    pub fn below(&mut self, n: u64) -> u64 {
        self.next().checked_rem(n).unwrap_or(0)
    }

    /// 次の 1 バイト。
    pub const fn byte(&mut self) -> u8 {
        let [byte, ..] = self.next().to_le_bytes();
        byte
    }

    /// 次の 16 ビット。
    pub const fn half(&mut self) -> u16 {
        let [.., a, b] = self.next().to_le_bytes();
        u16::from_le_bytes([a, b])
    }

    /// `items` のどれか (空なら `None`)。65536 個までの表なら全てを選びうる。
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        items.get(usize::from(self.half()).checked_rem(items.len())?).copied()
    }

    /// 次の 32 ビット。
    pub const fn word(&mut self) -> u32 {
        let [.., a, b, c, d] = self.next().to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    /// 偏りの無い真偽。
    pub const fn chance(&mut self) -> bool {
        self.next() & 1 == 1
    }

    /// データの領域 (`code` なら命令の辺りも) を指すことの多い値。
    pub fn value(&mut self, code: bool) -> u32 {
        match self.below(5) {
            0 => self.word(),
            // プログラムの命令の辺り (書き換えが実行中のブロックやこれから走る命令に当たるように)。
            4 if code => CODE.wrapping_add(low32(self.below(0x180))),
            1 => low32(self.below(32)),
            _ => DATA.wrapping_add(low32(self.below(u64::from(END.wrapping_sub(DATA))))),
        }
    }
}

/// 別名の頁: `page` の頁 (の始まりのアドレス) は `of` の頁と同じ実体を見せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alias {
    /// 別名の頁の始まりのアドレス。
    pub page: u32,
    /// 実体の頁の始まりのアドレス。
    pub of: u32,
}

/// 試験のメモリ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ram {
    /// [`CODE`] からの内容。
    pub bytes: Vec<u8>,
    /// 命令の領域にも書けるか (自分を書き換えるプログラム)。
    pub code_writable: bool,
    /// 頁を、別の頁と同じ実体の別名にする (読み書きだけができる)。どちらへの書き込みも両方の頁の
    /// 世代を進める。
    pub alias: Option<Alias>,
    generations: Vec<u64>,
    /// 全ての頁の世代を進めた回数の和 (どの頁の世代が変わっても変わる)。
    advanced: u64,
}

impl Ram {
    /// 全て 0 のメモリ。
    #[must_use]
    pub fn new(code_writable: bool) -> Ram {
        let len = usize::try_from(END.wrapping_sub(CODE)).unwrap_or(0);
        let pages = usize::try_from(END >> PAGE_BITS).unwrap_or(0);
        Ram { bytes: vec![0; len], code_writable, alias: None, generations: vec![0; pages], advanced: 0 }
    }

    /// 頁 `page` (アドレスを [`PAGE_BITS`] だけずらした番号) の書き込みの世代。
    #[must_use]
    pub fn generation(&self, page: u32) -> u64 {
        usize::try_from(page).ok().and_then(|page| self.generations.get(page)).copied().unwrap_or(0)
    }

    /// どれかの頁の書き込みの世代を進めた回数の和。同じ値の間は、どの頁の世代も変わっていない。
    #[must_use]
    pub const fn advanced(&self) -> u64 {
        self.advanced
    }

    /// `addr` の頁の書き込みの世代。
    #[must_use]
    pub fn generation_of(&self, addr: u32) -> u64 {
        self.generation(addr >> PAGE_BITS)
    }

    /// 命令の領域の内容。
    #[must_use]
    pub fn code(&self) -> &[u8] {
        self.bytes.get(..usize::try_from(DATA.wrapping_sub(CODE)).unwrap_or(0)).unwrap_or(&[])
    }

    /// 命令の領域の内容 (書き換える)。
    pub fn code_mut(&mut self) -> &mut [u8] {
        let len = usize::try_from(DATA.wrapping_sub(CODE)).unwrap_or(0);
        self.bytes.get_mut(..len).unwrap_or(&mut [])
    }

    /// データの領域の内容 (書き換える)。
    pub fn data_mut(&mut self) -> &mut [u8] {
        let start = usize::try_from(DATA.wrapping_sub(CODE)).unwrap_or(0);
        self.bytes.get_mut(start..).unwrap_or(&mut [])
    }

    /// データの領域を乱数で埋める。
    pub fn randomize_data(&mut self, rng: &mut Rng) {
        for byte in self.data_mut() {
            *byte = rng.byte();
        }
    }

    /// `addr` が別名の頁にあるなら、同じ実体の頁のアドレス。
    const fn physical(&self, addr: u32) -> u32 {
        match self.alias {
            Some(alias) if addr >> PAGE_BITS == alias.page >> PAGE_BITS => addr.wrapping_sub(alias.page).wrapping_add(alias.of),
            Some(_) | None => addr,
        }
    }

    /// `addr` から `len` バイトを `access` で使えるなら、内容の中の位置。
    fn check(&self, addr: u32, len: usize, access: Access) -> Result<usize, MemFault> {
        for offset in 0..u32::try_from(len).map_err(|_| MemFault { addr, access, cause: Cause::NotPresent })? {
            let Some(at) = addr.checked_add(offset) else { return Err(MemFault { addr, access, cause: Cause::NotPresent }) };
            if !(CODE..END).contains(&at) {
                return Err(MemFault { addr: at, access, cause: Cause::NotPresent });
            }
            let denied = match access {
                Access::Read => false,
                Access::Write => at < DATA && !self.code_writable,
                Access::Execute => at >= DATA,
            };
            if denied {
                return Err(MemFault { addr: at, access, cause: Cause::Protection });
            }
        }
        usize::try_from(self.physical(addr).wrapping_sub(CODE)).map_err(|_| MemFault { addr, access, cause: Cause::NotPresent })
    }

    /// `addr` の頁と、同じ実体を見せる頁の番号。
    fn pages(&self, addr: u32) -> [Option<u32>; 2] {
        let page = addr >> PAGE_BITS;
        let other = match self.alias.map(|alias| (alias.page >> PAGE_BITS, alias.of >> PAGE_BITS)) {
            Some((alias, of)) if page == alias => Some(of),
            Some((alias, of)) if page == of => Some(alias),
            Some(_) | None => None,
        };
        [Some(page), other]
    }

    fn read(&self, start: usize, out: &mut [u8], addr: u32, access: Access) -> Result<(), MemFault> {
        let part = self.bytes.get(start..start.saturating_add(out.len())).ok_or(MemFault { addr, access, cause: Cause::NotPresent })?;
        out.copy_from_slice(part);
        Ok(())
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let start = self.check(addr, out.len(), Access::Read)?;
        self.read(start, out, addr, Access::Read)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let start = self.check(addr, out.len(), Access::Execute)?;
        self.read(start, out, addr, Access::Execute)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let start = self.check(addr, data.len(), Access::Write)?;
        let fault = MemFault { addr, access: Access::Write, cause: Cause::NotPresent };
        self.bytes.get_mut(start..start.saturating_add(data.len())).ok_or(fault)?.copy_from_slice(data);
        for offset in 0..u32::try_from(data.len()).map_err(|_| fault)? {
            for page in self.pages(addr.wrapping_add(offset)).into_iter().flatten() {
                if let Some(generation) = usize::try_from(page).ok().and_then(|page| self.generations.get_mut(page)) {
                    *generation = generation.wrapping_add(1);
                    self.advanced = self.advanced.wrapping_add(1);
                }
            }
        }
        Ok(())
    }
}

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
        let pick = usize::try_from(rng.below(u64::try_from(prefixes.len()).unwrap_or(0))).unwrap_or(0);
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
        let small = f64::from(i32::try_from(rng.below(41)).unwrap_or(0).wrapping_sub(20));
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
            10 => [0x41DF_FFFF_FFE0_0000, 0x41E0_0000_0000_0000, 0xC1E0_0000_0010_0000, 0xC1E0_0000_0020_0000].get(usize::try_from(rng.below(4)).unwrap_or(0)).copied().unwrap_or(0),
            11 | 12 => small.to_bits(),
            _ => rng.next(),
        }
    } else {
        let small = f32::from(i16::try_from(rng.below(41)).unwrap_or(0).wrapping_sub(20));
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
            10 => [0x4F00_0000, 0xCF00_0000, 0x4EFF_FFFF, 0xCF00_0001].get(usize::try_from(rng.below(4)).unwrap_or(0)).copied().unwrap_or(0),
            11 | 12 => small.to_bits(),
            _ => rng.word(),
        })
    }
}

/// 持ち上げる SSE・SSE2 の命令 (スカラーとパックの浮動小数点の演算を含む。ときどき持ち上げない UNPCKLPS) を `count` 個並べた列。メモリのオペランドは
/// `[EBX + disp8]`。整数のレジスタを書く変換は EAX・ECX・EDX・ESI・EDI だけを書く (EBX・ESP・EBP は番地に使う)。
pub fn sse_program(rng: &mut Rng, count: usize) -> Vec<u8> {
    // (接頭辞 (0 は無し)、2 バイト目、メモリだけか、レジスタの側が整数のレジスタか、r/m が整数のレジスタになりうるか)
    const FORMS: [(u8, u8, bool, bool, bool); 84] = [
        (0, 0x28, false, false, false),
        (0, 0x29, false, false, false),
        (0, 0x10, false, false, false),
        (0, 0x11, false, false, false),
        (0x66, 0x28, false, false, false),
        (0x66, 0x29, false, false, false),
        (0x66, 0x6F, false, false, false),
        (0x66, 0x7F, false, false, false),
        (0xF3, 0x6F, false, false, false),
        (0xF3, 0x7F, false, false, false),
        (0xF3, 0x10, false, false, false),
        (0xF3, 0x11, false, false, false),
        (0xF2, 0x10, false, false, false),
        (0xF2, 0x11, false, false, false),
        (0x66, 0x6E, false, false, true),
        (0x66, 0x7E, false, false, true),
        (0xF3, 0x7E, false, false, false),
        (0x66, 0xD6, false, false, false),
        (0, 0xC3, true, true, false),
        (0, 0x54, false, false, false),
        (0, 0x55, false, false, false),
        (0, 0x56, false, false, false),
        (0, 0x57, false, false, false),
        (0x66, 0xEF, false, false, false),
        (0x66, 0xDF, false, false, false),
        (0xF3, 0x58, false, false, false),
        (0xF3, 0x59, false, false, false),
        (0xF3, 0x5C, false, false, false),
        (0xF3, 0x5E, false, false, false),
        (0xF3, 0x51, false, false, false),
        (0xF2, 0x58, false, false, false),
        (0xF2, 0x59, false, false, false),
        (0xF2, 0x5C, false, false, false),
        (0xF2, 0x5E, false, false, false),
        (0xF2, 0x51, false, false, false),
        (0xF3, 0x2A, false, false, true),
        (0xF2, 0x2A, false, false, true),
        (0xF3, 0x2D, false, true, false),
        (0xF2, 0x2C, false, true, false),
        (0, 0x14, false, false, false),
        (0xF3, 0x5D, false, false, false),
        (0xF3, 0x5F, false, false, false),
        (0xF2, 0x5D, false, false, false),
        (0xF2, 0x5F, false, false, false),
        (0, 0x58, false, false, false),
        (0, 0x59, false, false, false),
        (0, 0x5C, false, false, false),
        (0, 0x5E, false, false, false),
        (0, 0x51, false, false, false),
        (0, 0x5D, false, false, false),
        (0, 0x5F, false, false, false),
        (0x66, 0x58, false, false, false),
        (0x66, 0x59, false, false, false),
        (0x66, 0x5C, false, false, false),
        (0x66, 0x5E, false, false, false),
        (0x66, 0x51, false, false, false),
        (0x66, 0x5D, false, false, false),
        (0x66, 0x5F, false, false, false),
        (0, 0x12, false, false, false),
        (0, 0x13, true, false, false),
        (0x66, 0x12, true, false, false),
        (0x66, 0x13, true, false, false),
        (0, 0x16, false, false, false),
        (0x66, 0x16, true, false, false),
        (0, 0x17, true, false, false),
        (0x66, 0x17, true, false, false),
        (0, 0x15, false, false, false),
        (0x66, 0x14, false, false, false),
        (0x66, 0x15, false, false, false),
        (0x66, 0x60, false, false, false),
        (0x66, 0x61, false, false, false),
        (0x66, 0x62, false, false, false),
        (0x66, 0x68, false, false, false),
        (0x66, 0x69, false, false, false),
        (0x66, 0x6A, false, false, false),
        (0x66, 0x6C, false, false, false),
        (0x66, 0x6D, false, false, false),
        (0x66, 0xFE, false, false, false),
        (0x66, 0xD4, false, false, false),
        (0x66, 0xFA, false, false, false),
        (0x66, 0xFB, false, false, false),
        (0x66, 0x76, false, false, false),
        (0x66, 0x66, false, false, false),
        (0xF3, 0xE6, false, false, false),
    ];
    const WRITABLE: [u8; 5] = [0, 1, 2, 6, 7];
    let mut bytes = Vec::new();
    for _ in 0..count {
        if rng.below(4) == 0 {
            sse_selected(rng, &mut bytes);
            continue;
        }
        let index = usize::try_from(rng.below(u64::try_from(FORMS.len()).unwrap_or(1))).unwrap_or(0);
        let Some(&(prefix, opcode, mem_only, int_reg, int_rm)) = FORMS.get(index) else { continue };
        if prefix != 0 {
            bytes.push(prefix);
        }
        bytes.extend([0x0F, opcode]);
        let reg = if int_reg && !mem_only {
            WRITABLE.get(usize::try_from(rng.below(5)).unwrap_or(0)).copied().unwrap_or(0)
        } else {
            u8::try_from(rng.below(8)).unwrap_or(0)
        };
        if mem_only || rng.below(3) == 0 {
            // [EBX + disp8]: disp8 は 4 の倍数が多い。
            let disp = if rng.below(4) == 0 { rng.byte() } else { rng.byte() & 0xFC };
            bytes.extend([0x43 | (reg << 3), disp]);
        } else {
            let rm = if int_rm { WRITABLE.get(usize::try_from(rng.below(5)).unwrap_or(0)).copied().unwrap_or(0) } else { u8::try_from(rng.below(8)).unwrap_or(0) };
            bytes.push(0xC0 | (reg << 3) | rm);
        }
    }
    bytes
}

/// 即値で欄か量を選ぶ命令、レジスタだけの命令、STMXCSR・PREFETCH のどれか一つを `bytes` へ足す。
///
/// # 契約
/// - 後: 一つの命令の符号を `bytes` の末尾へ足す。書く整数のレジスタは EBX・ESP・EBP でなく、メモリのオペランドは \[EBX + disp8\]
/// - 変える: rng, bytes
fn sse_selected(rng: &mut Rng, bytes: &mut Vec<u8>) {
    /// r/m に置けるもの。
    #[derive(Clone, Copy)]
    enum Rm {
        /// XMM レジスタ。
        Xmm,
        /// レジスタ (読む XMM か整数のレジスタ) かメモリ。
        Any,
        /// メモリ。
        Mem,
    }
    // (接頭辞 (0 は無し)、2 バイト目、reg の欄 (None なら XMM の番号、Some(None) なら整数のレジスタ、Some(Some(n)) なら命令の番号)、r/m、即値を持つか)
    const FORMS: [(u8, u8, Option<Option<u8>>, Rm, bool); 22] = [
        (0, 0xC6, None, Rm::Any, true),
        (0x66, 0xC6, None, Rm::Any, true),
        (0x66, 0x70, None, Rm::Any, true),
        (0xF2, 0x70, None, Rm::Any, true),
        (0xF3, 0x70, None, Rm::Any, true),
        (0x66, 0xC4, None, Rm::Any, true),
        (0x66, 0xC5, Some(None), Rm::Xmm, true),
        (0, 0x50, Some(None), Rm::Xmm, false),
        (0x66, 0x50, Some(None), Rm::Xmm, false),
        (0x66, 0xD7, Some(None), Rm::Xmm, false),
        (0x66, 0x71, Some(Some(2)), Rm::Xmm, true),
        (0x66, 0x71, Some(Some(4)), Rm::Xmm, true),
        (0x66, 0x71, Some(Some(6)), Rm::Xmm, true),
        (0x66, 0x72, Some(Some(2)), Rm::Xmm, true),
        (0x66, 0x72, Some(Some(4)), Rm::Xmm, true),
        (0x66, 0x72, Some(Some(6)), Rm::Xmm, true),
        (0x66, 0x73, Some(Some(2)), Rm::Xmm, true),
        (0x66, 0x73, Some(Some(3)), Rm::Xmm, true),
        (0x66, 0x73, Some(Some(6)), Rm::Xmm, true),
        (0x66, 0x73, Some(Some(7)), Rm::Xmm, true),
        (0, 0xAE, Some(Some(3)), Rm::Mem, false),
        (0, 0x18, Some(Some(1)), Rm::Mem, false),
    ];
    const WRITABLE: [u8; 5] = [0, 1, 2, 6, 7];
    let index = usize::try_from(rng.below(u64::try_from(FORMS.len()).unwrap_or(1))).unwrap_or(0);
    let Some(&(prefix, opcode, reg, rm, immediate)) = FORMS.get(index) else { return };
    let any = u8::try_from(rng.below(8)).unwrap_or(0);
    let writable = WRITABLE.get(usize::try_from(rng.below(5)).unwrap_or(0)).copied().unwrap_or(0);
    let reg = match reg {
        None => any,
        Some(None) => writable,
        Some(Some(number)) => number,
    };
    let other = u8::try_from(rng.below(8)).unwrap_or(0);
    let memory = match rm {
        Rm::Xmm => false,
        Rm::Any => rng.below(3) == 0,
        Rm::Mem => true,
    };
    if prefix != 0 {
        bytes.push(prefix);
    }
    bytes.extend([0x0F, opcode]);
    if memory {
        bytes.extend([0x43 | (reg << 3), rng.byte() & 0xFC]);
    } else {
        bytes.push(0xC0 | (reg << 3) | other);
    }
    if immediate {
        // シフトの量は欄の幅の前後が多い。
        bytes.push(if rng.below(2) == 0 { rng.byte() } else { u8::try_from(rng.below(40)).unwrap_or(0) });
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
/// - 変える: rng, ram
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
/// - 変える: rng, ram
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
