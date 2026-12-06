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
pub use scratch::Scratch;

use sake_cpu::exec::{Access, Bus, Cause, MemFault};
use sake_cpu::{Cpu, Flags, Reg};

/// 命令の領域の始まり。
pub const CODE: u32 = 0x1000;
/// データの領域の始まり (命令の領域の終わり)。
pub const DATA: u32 = 0x3000;
/// メモリの終わり。
pub const END: u32 = 0x7000;
/// 世代を数える頁の大きさ (2 の冪の指数)。
pub const PAGE_BITS: u32 = 12;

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
    pub fn byte(&mut self) -> u8 {
        let [byte, ..] = self.next().to_le_bytes();
        byte
    }

    /// 次の 32 ビット。
    pub fn word(&mut self) -> u32 {
        let [.., a, b, c, d] = self.next().to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    /// 偏りの無い真偽。
    pub fn chance(&mut self) -> bool {
        self.next() & 1 == 1
    }

    /// データの領域 (`code` なら命令の辺りも) を指すことの多い値。
    pub fn value(&mut self, code: bool) -> u32 {
        match self.below(5) {
            0 => self.word(),
            // プログラムの命令の辺り (書き換えが実行中のブロックやこれから走る命令に当たるように)。
            4 if code => CODE.wrapping_add(low(self.below(0x180))),
            1 => low(self.below(32)),
            _ => DATA.wrapping_add(low(self.below(u64::from(END.wrapping_sub(DATA))))),
        }
    }
}

/// `value` の下位 32 ビット。
fn low(value: u64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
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
    fn physical(&self, addr: u32) -> u32 {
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
