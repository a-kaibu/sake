//! 差分試験の道具: メモリ、無作為な場合、比べ方。実行器は sake-wasmi (wasmi の上)。

use sake_cpu::decode::decode;
use sake_cpu::exec::{Access, Bus, Cause, Gate, MemFault, run};
use sake_cpu::inst::Op;
use sake_cpu::{Cpu, Flags, Reg};
use sake_wasm::dispatch::{Backing, Generation, PAGE_BITS, Space, Translator};
pub(super) use sake_wasmi::Wasmi;

pub(super) const CODE: u32 = 0x1000;
pub(super) const DATA: u32 = 0x3000;
pub(super) const END: u32 = 0x7000;
pub(super) const GATE: Gate = Gate { first: 0x2F00, last: 0x2FFF };

/// CODE から DATA の手前は読み出しと実行 (`code_writable` なら書き込みも)、DATA から END の
/// 手前は読み書きができる。頁ごとの世代は、書き込みのたびに増える。`alias` なら、ALIAS の頁は
/// CODE の頁と同じ実体の別名 (読み書きだけができる) で、どちらへの書き込みも両方の頁の世代を
/// 進める。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Ram {
    pub(super) bytes: Vec<u8>,
    generations: Vec<u64>,
    code_writable: bool,
    /// メモリの識別 ([`Backing::space`])。
    pub(super) space: u64,
    pub(super) alias: bool,
}

/// CODE の頁の別名の頁。
pub(super) const ALIAS: u32 = 0x6000;

impl Backing for Ram {
    fn generation(&self, page: u32) -> Generation {
        let contents = usize::try_from(page).ok().and_then(|page| self.generations.get(page)).copied().unwrap_or(0);
        Generation { map: 0, contents }
    }

    fn space(&self) -> Space {
        Space(self.space, 0)
    }
}

impl Ram {
    fn check(&self, addr: u32, len: usize, access: Access) -> Result<usize, MemFault> {
        for offset in 0..u32::try_from(len).unwrap() {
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
        let physical = if self.alias && addr >> PAGE_BITS == ALIAS >> PAGE_BITS { addr.wrapping_sub(ALIAS).wrapping_add(CODE) } else { addr };
        Ok(usize::try_from(physical.checked_sub(CODE).unwrap()).unwrap())
    }

    /// `addr` の頁の世代。
    pub(super) fn generation_of(&self, addr: u32) -> Generation {
        self.generation(addr >> PAGE_BITS)
    }

    /// `addr` の頁と、同じ実体を見せる頁。
    fn pages(&self, addr: u32) -> Vec<usize> {
        let page = addr >> PAGE_BITS;
        let mut pages = vec![usize::try_from(page).unwrap()];
        if self.alias && (page == ALIAS >> PAGE_BITS || page == CODE >> PAGE_BITS) {
            let other = if page == ALIAS >> PAGE_BITS { CODE >> PAGE_BITS } else { ALIAS >> PAGE_BITS };
            pages.push(usize::try_from(other).unwrap());
        }
        pages
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let start = self.check(addr, out.len(), Access::Read)?;
        out.copy_from_slice(&self.bytes[start..start.checked_add(out.len()).unwrap()]);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let start = self.check(addr, out.len(), Access::Execute)?;
        out.copy_from_slice(&self.bytes[start..start.checked_add(out.len()).unwrap()]);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let start = self.check(addr, data.len(), Access::Write)?;
        self.bytes[start..start.checked_add(data.len()).unwrap()].copy_from_slice(data);
        for offset in 0..u32::try_from(data.len()).unwrap() {
            for page in self.pages(addr.wrapping_add(offset)) {
                self.generations[page] = self.generations[page].checked_add(1).unwrap();
            }
        }
        Ok(())
    }
}

/// 決まった種からの乱数。
pub(super) struct Rng {
    state: u64,
    /// 値がコードの領域を指すこともある。
    code: bool,
}

impl Rng {
    pub(super) const fn new(seed: u64) -> Rng {
        Rng { state: seed, code: false }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.next().checked_rem(n).unwrap()
    }

    pub(super) fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[0]
    }

    fn word(&mut self) -> u32 {
        u32::try_from(self.next() >> 32).unwrap()
    }

    /// データの領域 (`code` ならコードの領域も) の中を指すことの多い値。
    fn value(&mut self) -> u32 {
        match self.below(5) {
            0 => self.word(),
            // プログラムの命令の辺り (書き換えが実行中のブロックやこれから走る命令に当たるように)。
            4 if self.code => CODE.checked_add(u32::try_from(self.below(0x180)).unwrap()).unwrap(),
            1 => u32::try_from(self.below(32)).unwrap(),
            _ => DATA.checked_add(u32::try_from(self.below(u64::from(END.checked_sub(DATA).unwrap()))).unwrap()).unwrap(),
        }
    }
}

/// 解読できる命令一つ (接頭辞・2 バイトの命令・ModRM を偏らせる)。
pub(super) fn instruction(rng: &mut Rng) -> (Vec<u8>, Op) {
    loop {
        let mut bytes = Vec::new();
        for _ in 0..rng.below(3) {
            bytes.push([0x66, 0xF3, 0xF2, 0x64, 0x65, 0x2E, 0x3E][usize::try_from(rng.below(7)).unwrap()]);
        }
        if rng.below(4) == 0 {
            bytes.push(0x0F);
        }
        for _ in 0..12 {
            bytes.push(rng.byte());
        }
        if let Ok(inst) = decode(&bytes, CODE) {
            bytes.truncate(usize::from(inst.len));
            return (bytes, inst.op);
        }
    }
}

/// 一つの場合: メモリ、状態、境界、実行量。
pub(super) struct Case {
    pub(super) ram: Ram,
    pub(super) cpu: Cpu,
    pub(super) gate: Option<Gate>,
    pub(super) budget: u64,
    pub(super) first: Op,
}

/// 種 `seed` から `count` 個の命令の場合を作る。`rewrite` ならコードの領域も書けて、値が
/// そこを指すこともある (自分を書き換えるプログラム)。
pub(super) fn case(seed: u64, count: usize, rewrite: bool) -> Case {
    let mut rng = Rng { state: seed, code: rewrite };
    let mut ram = Ram::new(rewrite);
    let mut at = 0usize;
    let mut first = None;
    for _ in 0..count {
        let (bytes, op) = instruction(&mut rng);
        first.get_or_insert(op);
        let end = at.checked_add(bytes.len()).unwrap();
        if end > usize::try_from(DATA.checked_sub(CODE).unwrap()).unwrap() {
            break;
        }
        ram.bytes[at..end].copy_from_slice(&bytes);
        at = end;
    }
    for byte in &mut ram.bytes[at..] {
        *byte = rng.byte();
    }
    let mut cpu = Cpu::new(CODE);
    for reg in Reg::ALL {
        cpu.set_reg(reg, rng.value());
    }
    cpu.set_reg(Reg::Esp, DATA.checked_add(0x2000 | (rng.word() & 0x0FFC)).unwrap());
    cpu.fs_base = rng.value();
    cpu.gs_base = rng.value();
    let tf = if rng.below(16) == 0 { Flags::TF } else { 0 };
    let df = if rng.below(4) == 0 { Flags::DF } else { 0 };
    cpu.flags = Flags::from_bits((rng.word() & Flags::STATUS) | tf | df | Flags::IF);
    let gate = (rng.below(2) == 0).then_some(GATE);
    Case { ram, cpu, gate, budget: rng.below(300).checked_add(1).unwrap(), first: first.unwrap() }
}

impl Ram {
    /// 全て 0 のメモリ。
    pub(super) fn new(code_writable: bool) -> Ram {
        let pages = usize::try_from(END >> PAGE_BITS).unwrap();
        Ram { bytes: vec![0; usize::try_from(END.checked_sub(CODE).unwrap()).unwrap()], generations: vec![0; pages], code_writable, space: 0, alias: false }
    }
}

/// 翻訳の統括。
pub(super) type Jit = Translator<Wasmi, sake_wasmi::Instance>;

/// 参照実行器と baseline で実行して比べる。
pub(super) fn compare(seed: u64, count: usize, rewrite: bool, translator: &mut Jit) -> Result<(), String> {
    compare_case(seed, case(seed, count, rewrite), translator)
}

/// 場合 `case` を参照実行器と baseline で実行して比べる。
pub(super) fn compare_case(seed: u64, case: Case, translator: &mut Jit) -> Result<(), String> {
    let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
    let expected = run(&mut cpu, &mut ram, case.gate, case.budget);
    let (mut cpu2, mut ram2) = (case.cpu, case.ram);
    let got = translator.run(&mut cpu2, &mut ram2, case.gate, case.budget).map_err(|error| format!("種 {seed}: {error:?}"))?;
    if (expected, cpu) != (got, cpu2) || ram != ram2 {
        return Err(format!("種 {seed} (最初の命令 {:?}): 参照 {expected:?} {cpu:?}、baseline {got:?} {cpu2:?}、メモリの一致 {}", case.first, ram == ram2));
    }
    Ok(())
}
