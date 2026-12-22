//! 64 ビットの CPU の差分試験: 無作為な命令の列・状態・メモリと、参照実行器の実行。CPU ごとに違う所は [`Guest`]。

use core::fmt::Debug;

use sake_cpu::ieee::Size;
use sake_isa::{Addr64, Bus, MemFault};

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
        5 => DATA.wrapping_add(0x100).wrapping_add(rng.below(0x3E0).wrapping_mul(16)),
        _ => DATA.wrapping_add(0x100).wrapping_add(rng.below(0x3E00)),
    }
}

/// 128 ビットの値。8・16・32・64 ビットの欄の境界の値が並びやすい。
pub fn vector(rng: &mut Rng) -> u128 {
    const EDGES: [u16; 10] = [0, 1, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0x8080, 0xFFFE, 0xFFFF];
    match rng.below(8) {
        0 => 0,
        1 => u128::MAX,
        2 => u128::from(rng.below(0x100)),
        3 | 4 => (0..8).fold(0, |value, _| value << 16 | u128::from(rng.pick(&EDGES).unwrap_or(0))),
        _ => u128::from(rng.next()) << 64 | u128::from(rng.next()),
    }
}

/// 倍精度の境界の値: 0、最小と最大の非正規化数、最小の正規化数とその隣、半分・1・奇数と偶数の間、整数の範囲の端とその隣、最大の正規化数、無限大、NaN。
const DOUBLES: [f64; 32] = [
    0.0, 5e-324, 2.225_073_858_507_201e-308, f64::MIN_POSITIVE, 2.225_073_858_507_202e-308, 1e-160, 0.499_999_999_999_999_94, 0.5, 0.75, 1.0, 1.5, 2.5, 3.0, 1.1, 1e10, 2_147_483_646.5, 2_147_483_647.0,
    2_147_483_647.5, 2_147_483_648.0, 4_294_967_295.0, 4_294_967_296.0, 4_503_599_627_370_495.5, 9_007_199_254_740_993.0, 9_223_372_036_854_774_784.0, 9_223_372_036_854_775_808.0, 18_446_744_073_709_549_568.0,
    18_446_744_073_709_551_616.0, 3.402_823_466_385_288_6e38, 1e-40, 1e200, f64::MAX, f64::INFINITY,
];

/// 倍精度の値のビット。境界の値、近い大きさどうしの値、小さい整数、無作為なビット (NaN を含む)。
pub fn double(rng: &mut Rng) -> u64 {
    let sign = rng.next() & 1 << 63;
    sign ^ match rng.below(8) {
        0 | 1 => rng.pick(&DOUBLES).unwrap_or(0.0).to_bits(),
        2 => rng.pick(&[0x7FF8_0000_0000_0000, 0x7FF0_0000_0000_0001, 0x7FF8_0000_0000_1234]).unwrap_or(0),
        3 => rng.next() >> 1,
        4 => f64::from(rng.byte()).to_bits(),
        _ => rng.below(8).wrapping_add(1020) << 52 | rng.next() >> 12,
    }
}

/// 単精度の値のビット ([`double`] と同じ分け方)。
pub fn single(rng: &mut Rng) -> u32 {
    let sign = rng.word() & 1 << 31;
    let most = f32::MAX.to_bits();
    sign ^ match rng.below(8) {
        0 | 1 => rng.pick(&[0, 1, 0x7F_FFFF, 0x80_0000, 0x80_0001, 0x3EFF_FFFF, 0x3F00_0000, 0x3F80_0000, 0x3FC0_0000, 0x4020_0000, 0x4B00_0001, 0x4EFF_FFFF, 0x4F00_0000, 0x4F80_0000, 0x5EFF_FFFF, 0x5F00_0000, 0x5F80_0000, most, 0x7F80_0000]).unwrap_or(0),
        2 => rng.pick(&[0x7FC0_0000, 0x7F80_0001, 0x7FC0_1234]).unwrap_or(0),
        3 => rng.word() >> 1,
        4 => f32::from(rng.byte()).to_bits(),
        _ => u32::from(rng.byte() & 7).wrapping_add(124) << 23 | rng.word() >> 9,
    }
}

/// 普通の大きさ (2 の -3 乗から 5 乗) の正の値の並ぶ 128 ビットの値。
pub fn plain(rng: &mut Rng, size: Size) -> u128 {
    match size {
        Size::Double => (0..2).fold(0, |value, _| value << 64 | u128::from(rng.below(8).wrapping_add(1020) << 52 | rng.next() >> 12)),
        Size::Single => (0..4).fold(0, |value, _| value << 32 | u128::from(u32::from(rng.byte() & 7).wrapping_add(124) << 23 | rng.word() >> 9)),
    }
}

/// 浮動小数点の欄の並びやすい 128 ビットの値。単精度四つか倍精度二つで、二つに一つはどの欄も普通の大きさの値。
pub fn floats(rng: &mut Rng) -> u128 {
    let size = if rng.chance() { Size::Double } else { Size::Single };
    match size {
        size if rng.chance() => plain(rng, size),
        Size::Double => (0..2).fold(0, |value, _| value << 64 | u128::from(double(rng))),
        Size::Single => (0..4).fold(0, |value, _| value << 32 | u128::from(single(rng))),
    }
}

/// `bytes` の `at` から `data` を書く (端を越える分は書かない)。
pub(crate) fn put(bytes: &mut [u8], at: usize, data: &[u8]) {
    for (slot, byte) in bytes.iter_mut().skip(at).zip(data) {
        *slot = *byte;
    }
}

/// 差分試験のできる 64 ビットの CPU の状態。
pub trait Guest: Copy + Debug + PartialEq {
    /// 命令の領域を埋めるバイト。並べると、完了しない命令になる。
    const BLANK: u8;
    /// 一つの命令の最大のバイト数。
    const LONGEST: usize;
    /// 命令の領域の先頭から始める、無作為な状態。
    fn entry(rng: &mut Rng) -> Self;
    /// 無作為な一つの命令のバイト列 (後に余りがあってよい)。`before` は前の命令までのバイト列。
    fn encoding(rng: &mut Rng, before: &[u8]) -> Vec<u8>;
    /// 番地 `pc` の命令のバイト数。解読できなければ `None`。
    fn length(ram: &mut Flat, pc: u64) -> Option<usize>;
    /// 参照実行器で命令を一つ実行する。完了したか。
    fn step<B: Bus<Addr64>>(&mut self, bus: &mut B) -> bool;
    /// 次の命令が完了するときでも、翻訳した側がその前で止まって参照実行器へ戻してよいか (例外の印を変えうる浮動小数点の命令など)。
    fn declines(&self, ram: &mut Flat) -> bool;
    /// 次の命令の番地。
    fn pc(&self) -> u64;
    /// ブロックが変えうる状態の表示。
    fn shown(&self) -> String;
}

/// 一つの場合: メモリと入口の状態。
#[derive(Clone, Debug)]
pub struct Case<C> {
    /// メモリ。
    pub ram: Flat,
    /// 入口の状態。
    pub cpu: C,
    /// 命令の列の長さ (バイト)。
    pub len: usize,
}

/// 参照実行器の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran<C> {
    /// 完了した命令の数。
    pub steps: usize,
    /// 止まったときの状態。
    pub cpu: C,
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
pub fn case<C: Guest>(seed: u64, count: usize, lifts: impl Fn(&mut Flat, u64) -> Option<bool>) -> Case<C> {
    let mut rng = Rng::new(seed);
    let mut ram = Flat { base: CODE, read_only: READ_ONLY, bytes: vec![C::BLANK; 0x6000] };
    for byte in ram.bytes.iter_mut().skip(CODE_BYTES) {
        *byte = rng.byte();
    }
    // 四つに一つの 16 バイトは、浮動小数点の値。
    for slot in ram.bytes.chunks_exact_mut(16).skip(CODE_BYTES / 16) {
        if rng.below(4) == 0 {
            slot.copy_from_slice(&floats(&mut rng).to_le_bytes());
        }
    }
    let mut cpu = C::entry(&mut rng);
    let entry = cpu;
    let (mut now, mut at) = (ram.clone(), 0usize);
    for index in 1..=count {
        let (len, ended) = loop {
            let bytes = C::encoding(&mut rng, ram.bytes.get(..at).unwrap_or_default());
            let mut trial = now.clone();
            put(&mut trial.bytes, at, &bytes);
            let Some(branch) = lifts(&mut trial, cpu.pc()) else { continue };
            let Some(len) = C::length(&mut trial, cpu.pc()) else { continue };
            if branch && index != count {
                continue;
            }
            let bytes = bytes.get(..len).unwrap_or(&bytes);
            put(&mut trial.bytes, at, &vec![C::BLANK; C::LONGEST]);
            put(&mut trial.bytes, at, bytes);
            let (mut after, mut moved) = (trial.clone(), cpu);
            let completed = moved.step(&mut after);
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
pub fn reference<C: Guest>(cpu: &C, ram: &mut Flat, steps: usize, code: (u64, u64)) -> Ran<C> {
    let mut cpu = *cpu;
    let wrote = core::cell::Cell::new(false);
    let mut bus = Watched { ram, code, wrote: &wrote };
    for done in 0..steps {
        if !cpu.step(&mut bus) {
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
