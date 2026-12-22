//! 64 ビットの x86 の差分試験: 無作為な命令の列・状態・メモリと、参照実行器 (sake-x64) の実行。

use sake_cpu::Flags;
use sake_isa::{Addr64, Bus, MemFault};
use sake_x64::exec::{fetch_decode, step};
use sake_x64::{Cpu, Reg};

use crate::{Flat, Rng};

/// 命令の領域。4 GiB より上に置く (番地の上の語を落とした式を見つける)。
pub const CODE: u64 = 0x7_0000_1000;
/// 読み書きする領域。
pub const DATA: u64 = CODE + 0x1000;
/// 読むだけの領域。
pub const READ_ONLY: u64 = DATA + 0x4000;
/// 領域の終わり。
pub const END: u64 = READ_ONLY + 0x1000;

/// 境界の値に寄せた 64 ビットの値。半分は読み書きする領域を指す。
pub fn value(rng: &mut Rng) -> u64 {
    const EDGES: [u64; 14] = [0, 1, 0x7F, 0x80, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x1_0000_0000, 0x7FFF_FFFF_FFFF, 1 << 47, 0xFFFF_8000_0000_0000, 1 << 63, u64::MAX];
    match rng.below(8) {
        0 => rng.pick(&EDGES).unwrap_or(0),
        1 => rng.next(),
        2 | 3 => rng.next() & 0xFF,
        4 if rng.below(8) == 0 => CODE.wrapping_add(rng.below(0x40)),
        _ => DATA.wrapping_add(0x100).wrapping_add(rng.below(0x3E00)),
    }
}

/// `bytes` の `at` から `data` を書く (端を越える分は書かない)。
fn put(bytes: &mut [u8], at: usize, data: &[u8]) {
    for (slot, byte) in bytes.iter_mut().skip(at).zip(data) {
        *slot = *byte;
    }
}

/// 無作為な一つの命令のバイト列: 接頭辞、REX、番号、続き。続きを同じバイトで埋めることが多い (変位と即値が小さい数か負の数になる)。
#[must_use]
pub fn encoding(rng: &mut Rng) -> [u8; 15] {
    let mut head = Vec::new();
    if rng.below(4) == 0 {
        head.extend(rng.pick(&[0x66, 0x66, 0x67, 0x64, 0x65, 0xF0]));
    }
    if rng.below(4) != 0 {
        head.push(0x40 | (rng.byte() & 0x0F));
    }
    if rng.below(3) == 0 {
        head.push(0x0F);
    }
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.byte());
    put(&mut bytes, 0, &head);
    if let Some(fill) = rng.pick(&[None, Some(0u8), Some(0), Some(0xFF)]).flatten() {
        for byte in bytes.iter_mut().skip(head.len().wrapping_add(3)) {
            *byte = fill;
        }
    }
    bytes
}

/// 一つの場合: メモリと入口の状態。
#[derive(Clone, Debug)]
pub struct Case {
    /// メモリ。
    pub ram: Flat,
    /// 入口の状態。
    pub cpu: Cpu,
    /// 命令の列の長さ (バイト)。
    pub len: usize,
}

/// 参照実行器の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 完了した命令の数。
    pub steps: usize,
    /// 止まったときの状態。
    pub cpu: Cpu,
    /// 次の命令が完了しなかった。
    pub left: bool,
    /// 最後に完了した命令が、命令の範囲を書いた。
    pub rewritten: bool,
}

/// 命令の領域のバイト数。
const CODE_BYTES: usize = 0x1000;
const _: () = assert!(DATA - CODE == 0x1000 && END - CODE == 0x6000, "領域の大きさ");

/// 命令の領域が変わったか。
fn wrote_code(before: &Flat, after: &Flat) -> bool {
    before.bytes.iter().zip(&after.bytes).take(CODE_BYTES).any(|(before, after)| before != after)
}

/// 種 `seed` から、`lifts` が選ぶ命令が最大 `count` 個 (最後は分岐のこともある) の場合を作る。`lifts` は、番地の命令一つを翻訳する側が
/// 扱うなら、それが分岐か。命令は、参照実行器で動かしながら、完了するものを選ぶ (16 個に 1 個は、完了しない命令で終える)。
pub fn case(seed: u64, count: usize, lifts: impl Fn(&mut Flat, u64) -> Option<bool>) -> Case {
    let mut rng = Rng::new(seed);
    // 命令の領域は HLT (利用者のコードには許されない命令) で埋める。
    let mut ram = Flat { base: CODE, read_only: READ_ONLY, bytes: vec![0xF4; 0x6000] };
    for byte in ram.bytes.iter_mut().skip(CODE_BYTES) {
        *byte = rng.byte();
    }
    let mut cpu = Cpu::new(CODE);
    for reg in Reg::ALL {
        let value = value(&mut rng);
        cpu.set_reg(reg, value);
    }
    cpu.set_reg(Reg::Rsp, DATA.wrapping_add(0x2000).wrapping_add(rng.below(64)));
    cpu.fs_base = rng.below(0x40);
    cpu.gs_base = if rng.chance() { 0 } else { rng.next() & 0xFFF8 };
    cpu.flags = Flags::from_bits((rng.word() & (Flags::STATUS | Flags::DF)) | Flags::IF);
    let entry = cpu;
    let (mut now, mut at) = (ram.clone(), 0usize);
    for index in 1..=count {
        let (len, ended) = loop {
            let bytes = encoding(&mut rng);
            let mut trial = now.clone();
            put(&mut trial.bytes, at, &bytes);
            let Some(branch) = lifts(&mut trial, cpu.rip) else { continue };
            let Ok(inst) = fetch_decode(&mut trial, cpu.rip) else { continue };
            let len = usize::from(inst.len);
            if branch && index != count {
                continue;
            }
            let bytes = bytes.get(..len).unwrap_or(&bytes);
            put(&mut trial.bytes, at, &[0xF4; 15]);
            put(&mut trial.bytes, at, bytes);
            let (mut after, mut moved) = (trial.clone(), cpu);
            let completed = step(&mut moved, &mut after).is_ok();
            if !completed && rng.below(16) != 0 {
                continue;
            }
            put(&mut ram.bytes, at, bytes);
            let ended = !completed || wrote_code(&trial, &after);
            (now, cpu) = (after, moved);
            break (len, ended);
        };
        at = at.wrapping_add(len);
        if ended {
            break;
        }
    }
    Case { ram, cpu: entry, len: at }
}

/// 参照実行器で `steps` 個の命令を実行する。完了しない命令か、`code` の範囲を書いた命令の後で止まる。
pub fn reference(cpu: &Cpu, ram: &mut Flat, steps: usize, code: (u64, u64)) -> Ran {
    let mut cpu = *cpu;
    let wrote = core::cell::Cell::new(false);
    let mut bus = Watched { ram, code, wrote: &wrote };
    for done in 0..steps {
        if step(&mut cpu, &mut bus).is_err() {
            return Ran { steps: done, cpu, left: true, rewritten: false };
        }
        if wrote.get() {
            return Ran { steps: done.wrapping_add(1), cpu, left: false, rewritten: true };
        }
    }
    Ran { steps, cpu, left: false, rewritten: false }
}

/// `code` の範囲に重なる書き込みを知らせるメモリ。
struct Watched<'a> {
    ram: &'a mut Flat,
    code: (u64, u64),
    wrote: &'a core::cell::Cell<bool>,
}

impl Bus<Addr64> for Watched<'_> {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.ram.load(addr, out)
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.ram.fetch(addr, out)
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        self.ram.store(addr, data)?;
        let inside = |distance: u64| (self.code.0..self.code.1).contains(&addr.get().wrapping_add(distance));
        if data.iter().zip(0u64..).any(|(_, distance)| inside(distance)) {
            self.wrote.set(true);
        }
        Ok(())
    }
}

/// ブロックが変えうる状態の表示。
#[must_use]
pub fn shown(cpu: &Cpu) -> String {
    let regs: Vec<String> = Reg::ALL.map(|reg| format!("{reg:?}={:#x}", cpu.reg(reg))).into();
    format!("{} rip={:#x} flags={:#x}", regs.join(" "), cpu.rip, cpu.flags.bits())
}

