//! 速い経路の差分試験: ゲストのメモリを実行器の領域 (wasmi の `env.guest`) に置き、表 (kome の
//! `SoftTlb` と同じ約束の試験の表) を持つメモリで、baseline と最適化の段のブロックが参照実行器と
//! 等しいことを確かめる。ブロックは表で当たったアクセスを領域へ直に読み書きするので、当たりが
//! 起きていること (遅い経路へ来たアクセスが参照実行器のアクセスより十分に少ないこと) も確かめる。
//!
//! 表の約束 (kome の `SoftTlb::fill`・`protect_code` と同じ):
//!
//! - 読み出しで外れたら、読み出しの側だけを載せる (書き込みの側は空のまま)。
//! - 書き込みで外れたら、書ける頁なら両方の側を載せる。
//! - 翻訳したコードの頁 ([`Backing::protect_code`]) は、どの別名からも書き込みの側を載せない。

use std::collections::BTreeSet;

use proptest::prelude::*;
use sake_cpu::exec::{Bus, MemFault, run};
use sake_cpu::Cpu;
use sake_wasm::abi::{TLB_NEVER, TLB_SLOTS};
use sake_wasm::dispatch::{Backing, Fast, FastTable, Generation, Limits, PAGE_BITS, Space, Stamp};
use sake_wasm::region::{BlockRegion, Region, RegionSource};

use super::harness::{CODE, Case, DATA, Jit, Ram, case, eager};

/// 試験のメモリの終わり。
const END: u32 = sake_harness::END;

/// 試験の表: 項目ごとに読み出しの頁・書き込みの頁・位置の差と、変更の番号 (項目を書き換えられる形で
/// 貸すたびに進む)。
struct Table(Vec<[u32; 3]>, u64);

impl Table {
    fn entries_mut(&mut self) -> &mut Vec<[u32; 3]> {
        self.1 = self.1.wrapping_add(1);
        &mut self.0
    }
}

impl FastTable for Table {
    fn slots(&self) -> u32 {
        u32::try_from(self.0.len()).unwrap()
    }

    fn host_addr(&self) -> usize {
        self.0.as_ptr().addr()
    }

    fn epoch(&self) -> u64 {
        self.1
    }

    fn copy_to(&self, out: &mut [u8]) -> bool {
        let words: Vec<u8> = self.0.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        if words.len() != out.len() {
            return false;
        }
        out.copy_from_slice(&words);
        true
    }
}

/// 内容を実行器の領域に置いた試験のメモリ。領域が本物で、`ram` の内容はアクセスのたびに触れる頁を
/// 領域から写して使う (書き込みなら写し戻す)。
struct FastRam {
    ram: Ram,
    region: sake_wasmi::WasmiRegion,
    kept: Kept,
    /// 遅い経路へ来た 1・2・4 バイトの読み書きの数と、そのうちの書き込みの数。
    words: u64,
    stores: u64,
}

/// 同じメモリの識別の次の場合へ持ち越す表と、翻訳したコードの頁 (実体の頁の番号)。統括は同じ
/// 識別のブロックを使い直すので、本物のメモリと同じく、その頁の保護も残す。
struct Kept {
    table: Table,
    protected: BTreeSet<u32>,
}

impl Kept {
    fn new() -> Kept {
        Kept { table: Table(vec![[TLB_NEVER; 3]; usize::try_from(TLB_SLOTS).unwrap()], 0), protected: BTreeSet::new() }
    }
}

/// `addr` から `len` バイトが触れる頁。
fn pages(addr: u32, len: usize) -> impl Iterator<Item = u32> {
    let last = u64::from(addr).checked_add(u64::try_from(len.max(1)).unwrap()).unwrap().checked_sub(1).unwrap();
    let last = u32::try_from((last >> PAGE_BITS).min(u64::from(u32::MAX >> PAGE_BITS))).unwrap();
    (addr >> PAGE_BITS)..=last
}

impl FastRam {
    fn new(ram: Ram, mut region: sake_wasmi::WasmiRegion, kept: Kept) -> FastRam {
        region.reserve(u64::try_from(ram.bytes.len()).unwrap()).unwrap();
        assert!(region.write(0, &ram.bytes));
        FastRam { ram, region, kept, words: 0, stores: 0 }
    }

    /// 頁 `page` に見えている実体の頁。
    fn physical(&self, page: u32) -> u32 {
        match self.ram.alias {
            Some(alias) if alias.page >> PAGE_BITS == page => alias.of >> PAGE_BITS,
            Some(_) | None => page,
        }
    }

    /// 実体の頁 `page` の、領域 (と `ram.bytes`) の中の位置。メモリの外なら `None`。
    fn position(page: u32) -> Option<usize> {
        ((CODE >> PAGE_BITS)..(END >> PAGE_BITS)).contains(&page).then(|| usize::try_from((page << PAGE_BITS).checked_sub(CODE).unwrap()).unwrap())
    }

    /// 触れる頁を領域から `ram` へ写す。
    fn pull(&mut self, addr: u32, len: usize) {
        for page in pages(addr, len) {
            if let Some(at) = Self::position(self.physical(page)) {
                assert!(self.region.read(u64::try_from(at).unwrap(), &mut self.ram.bytes[at..at.checked_add(4096).unwrap()]));
            }
        }
    }

    /// 触れる頁を `ram` から領域へ写す。
    fn push(&mut self, addr: u32, len: usize) {
        for page in pages(addr, len) {
            if let Some(at) = Self::position(self.physical(page)) {
                assert!(self.region.write(u64::try_from(at).unwrap(), &self.ram.bytes[at..at.checked_add(4096).unwrap()]));
            }
        }
    }

    /// 全ての内容を領域から `ram` へ写した、試験のメモリと、持ち越すもの。
    fn finish(mut self) -> (Ram, Kept) {
        let len = self.ram.bytes.len();
        assert!(self.region.read(0, &mut self.ram.bytes[..len]));
        (self.ram, self.kept)
    }

    fn count(&mut self, len: usize) {
        if fast_length(len) {
            self.words = self.words.checked_add(1).unwrap();
        }
    }
}

impl Bus for FastRam {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.count(out.len());
        self.pull(addr, out.len());
        self.ram.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.pull(addr, out.len());
        self.ram.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.count(data.len());
        self.stores = self.stores.checked_add(1).unwrap();
        self.pull(addr, data.len());
        let stored = self.ram.store(addr, data);
        self.push(addr, data.len());
        stored
    }
}

impl Backing for FastRam {
    fn generation(&self, page: u32) -> Generation {
        self.ram.generation(page)
    }

    fn space(&self) -> Space {
        self.ram.space()
    }

    fn stamp(&self) -> Option<Stamp> {
        self.ram.stamp()
    }

    fn watch(&mut self, page: u32) {
        self.ram.watch(page);
    }

    fn unwatch(&mut self) {
        self.ram.unwatch();
    }

    fn watched_writes(&self) -> u64 {
        self.ram.watched_writes()
    }

    fn fast(&self) -> Option<Fast<'_>> {
        Some(Fast { table: &self.kept.table, region: self.region.base() })
    }

    fn missed(&mut self, addr: u32, write: bool) {
        let page = addr >> PAGE_BITS;
        let physical = self.physical(page);
        let Some(at) = Self::position(physical) else { return };
        let tag = page << PAGE_BITS;
        let addend = u32::try_from(at).unwrap().wrapping_sub(tag);
        let writable = (page >= DATA >> PAGE_BITS || self.ram.code_writable) && !self.kept.protected.contains(&physical);
        let entry = &mut self.kept.table.entries_mut()[usize::try_from(page & (TLB_SLOTS - 1)).unwrap()];
        if write {
            if writable {
                *entry = [tag, tag, addend];
            }
        } else if entry[0] != tag {
            *entry = [tag, TLB_NEVER, addend];
        }
    }

    fn protect_code(&mut self, page: u32) -> bool {
        let physical = self.physical(page);
        self.kept.protected.insert(physical);
        // 項目を書き換えうるので、変更の番号を進める。
        self.kept.table.entries_mut();
        for index in 0..self.kept.table.0.len() {
            let write = self.kept.table.0[index][1];
            if write != TLB_NEVER && self.physical(write >> PAGE_BITS) == physical {
                self.kept.table.0[index][1] = TLB_NEVER;
            }
        }
        true
    }

    fn release_code(&mut self) {
        self.kept.protected.clear();
    }
}

/// 参照実行器と、速い経路の表を持つメモリの上の統括で `case` を実行して比べる。`space` は
/// メモリの識別、`kept` は同じ識別の前の場合から持ち越した表と保護 (新しい識別なら空)。参照実行器と
/// 統括の遅い経路の 1・2・4 バイトの読み書きの数を返す。
fn compare(seed: u64, case: Case, space: u64, translator: &mut Jit, kept: &mut Option<Kept>) -> Result<(u64, u64), String> {
    compare_counts(seed, case, space, translator, kept).map(|counts| (counts.reference, counts.slow))
}

/// 一つの場合の読み書きの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counts {
    /// 参照実行器の 1・2・4 バイトの読み書き。
    reference: u64,
    /// 統括の遅い経路の 1・2・4 バイトの読み書き。
    slow: u64,
    /// 統括の遅い経路の書き込み。
    stores: u64,
}

/// [`compare`] の、読み書きの数の全て。
fn compare_counts(seed: u64, mut case: Case, space: u64, translator: &mut Jit, kept: &mut Option<Kept>) -> Result<Counts, String> {
    case.ram.space = space;
    let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
    let mut reference_words = 0u64;
    let mut counted = sake_harness::Observed {
        bus: &mut ram,
        seen: |_, _, len: usize, _| {
            if fast_length(len) {
                reference_words = reference_words.checked_add(1).unwrap();
            }
        },
    };
    let expected = run(&mut cpu, &mut counted, case.gate, case.budget);
    let region = translator.engine_mut().region();
    let mut fast = FastRam::new(case.ram, region, kept.take().unwrap_or_else(Kept::new));
    let mut got_cpu: Cpu = case.cpu;
    let got = translator.run(&mut got_cpu, &mut fast, case.gate, case.budget).map_err(|error| format!("種 {seed}: {error:?}"))?;
    let (words, stores) = (fast.words, fast.stores);
    let (got_ram, left) = fast.finish();
    *kept = Some(left);
    // 速い経路の書き込みは世代を進めないので、世代は比べない (翻訳したコードの頁への書き込みは遅い
    // 経路を通って世代を進める。それが崩れれば、自分を書き換える場合の結果が参照実行器と違う)。
    if (expected, cpu) != (got, got_cpu) || got_ram.bytes != ram.bytes {
        return Err(format!("種 {seed} (最初の命令 {:?}): 参照 {expected:?} {cpu:?}、統括 {got:?} {got_cpu:?}、内容の一致 {}", case.first, got_ram.bytes == ram.bytes));
    }
    Ok(Counts { reference: reference_words, slow: words, stores })
}

/// ブロックが速い経路で引くアクセスの長さ (1・2・4 バイトと SSE の 8・16 バイト)。数える側は実装 (abi::fills) と
/// 別に書く。
fn fast_length(len: usize) -> bool {
    matches!(len, 1 | 2 | 4 | 8 | 16)
}

/// baseline の統括。
fn baseline() -> Jit {
    super::harness::jit(Limits::DEFAULT)
}

/// 種 `seeds` の場合を、種ごとに新しい統括 (`make`) の上で `rounds` 度ずつ (同じメモリの識別で。
/// 二度目からは最適化の段のブロックも走る) 比べ、参照実行器と統括の遅い経路の読み書きの数の合計を返す。
fn sweep(seeds: core::ops::Range<u64>, rewrite: bool, rounds: u32, make: fn() -> Jit) -> (u64, u64) {
    let (mut reference, mut slow) = (0u64, 0u64);
    for seed in seeds {
        let mut translator = make();
        let count = 1usize.checked_add(usize::try_from(seed % 40).unwrap()).unwrap();
        let mut kept = None;
        for _ in 0..rounds {
            let (r, s) = compare(seed, case(seed, count, rewrite), seed.checked_add(1).unwrap(), &mut translator, &mut kept).unwrap();
            reference = reference.checked_add(r).unwrap();
            slow = slow.checked_add(s).unwrap();
        }
    }
    (reference, slow)
}

/// 当たりが起きている: 遅い経路へ来た読み書きが、参照実行器の読み書きの 6 割より少ない (無作為な
/// 場合は短く、頁ごとの最初のアクセスは外れる)。
fn assert_hits((reference, slow): (u64, u64)) {
    assert!(reference > 3000, "参照実行器の読み書きが {reference} 回");
    assert!(slow.checked_mul(10).unwrap() < reference.checked_mul(6).unwrap(), "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
}

/// baseline のブロックが、表で当たったアクセスを領域へ直に読み書きしても参照実行器と等しい。
#[test]
fn baseline_blocks_with_the_fast_path_run_the_same() {
    // 無作為な列には x87 の命令も入り、ブロックはその前で参照実行器へ抜ける。読み書きの数を
    // 確かめられるだけ集めるので、種を多めに取る。
    assert_hits(sweep(0..1800, false, 1, baseline));
}

/// 最適化の段のブロックが、表で当たったアクセスを領域へ直に読み書きしても参照実行器と等しい。
#[test]
fn optimized_blocks_with_the_fast_path_run_the_same() {
    assert_hits(sweep(0..1000, false, 2, eager));
}

/// SSE の命令の列 (広い読み書きは XMM の半分から直に書き、受け渡しの領域から直に読む) の最適化の段のブロックが、
/// 表で当たったアクセスを領域へ直に読み書きしても参照実行器と等しい。
#[test]
fn sse_blocks_with_the_fast_path_run_the_same() {
    let (mut reference, mut slow) = (0u64, 0u64);
    for seed in 0..1500u64 {
        let mut translator = eager();
        let count = 1usize.checked_add(usize::try_from(seed % 10).unwrap()).unwrap();
        let mut kept = None;
        for _ in 0..2 {
            let (r, s) = compare(seed, super::harness::sse_case(seed, count), seed.checked_add(1).unwrap(), &mut translator, &mut kept).unwrap();
            reference = reference.checked_add(r).unwrap();
            slow = slow.checked_add(s).unwrap();
        }
    }
    assert_hits((reference, slow));
}

/// `code` を CODE に置いて実行量 `budget` で、`make` の統括の上で `rounds` 度比べる。参照実行器と統括の
/// 遅い経路の読み書きの数 (最後の周の分)。
fn program(code: &[u8], budget: u64, rounds: u32, make: fn() -> Jit) -> (u64, u64) {
    let counts = program_counts(code, budget, rounds, make);
    (counts.reference, counts.slow)
}

/// [`program`] の、読み書きの数の全て。
fn program_counts(code: &[u8], budget: u64, rounds: u32, make: fn() -> Jit) -> Counts {
    let (ram, cpu) = super::harness::program(code);
    let first = sake_cpu::decode::decode(code, CODE).unwrap().op;
    let mut translator = make();
    let mut kept = None;
    let mut last = Counts { reference: 0, slow: 0, stores: 0 };
    for _ in 0..rounds {
        let case = Case { ram: ram.clone(), cpu, gate: None, budget, first };
        last = compare_counts(0, case, 1, &mut translator, &mut kept).unwrap();
    }
    last
}

/// baseline (一度) と、最適化の段 (二度目に上がったブロックで走る)。
const TIERS: [(fn() -> Jit, u32); 2] = [(baseline, 1), (eager, 2)];

/// データの配列の 4 バイトを読んで足して書く周 (256 周): 頁ごとに最初の読み出しと書き込みだけが
/// 遅い経路を通る。
const SUM: [u8; 24] = [
    0xBE, 0x00, 0x30, 0x00, 0x00, // mov esi, DATA
    0xB9, 0x00, 0x01, 0x00, 0x00, // mov ecx, 256
    0x8B, 0x06, // mov eax, [esi]
    0x83, 0xC0, 0x03, // add eax, 3
    0x89, 0x06, // mov [esi], eax
    0x83, 0xC6, 0x04, // add esi, 4
    0x49, // dec ecx
    0x75, 0xF3, // jnz (mov eax, [esi])
    0xF4, // hlt
];

/// 頁の境を跨いで 2 バイトと 1 バイトを読み書きする周 (32 周、0x3FF0 から 1 バイトずつ進む):
/// 頁を跨ぐ 2 バイトのアクセス (0x3FFF) は遅い経路を通り、それ以外は当たる。
const STRADDLE: [u8; 23] = [
    0xBE, 0xF0, 0x3F, 0x00, 0x00, // mov esi, 0x3FF0
    0xB9, 0x20, 0x00, 0x00, 0x00, // mov ecx, 32
    0x66, 0x83, 0x06, 0x01, // add word [esi], 1
    0x80, 0x46, 0x01, 0x05, // add byte [esi+1], 5
    0x46, // inc esi
    0x49, // dec ecx
    0x75, 0xF4, // jnz (add word [esi], 1)
    0xF4, // hlt
];

/// 周の中の 4 バイトの読み書きは、baseline でも最適化の段でも、ほとんど全て速い経路で当たる。
#[test]
fn a_loop_over_data_takes_the_fast_path() {
    for (make, rounds) in TIERS {
        let (reference, slow) = program(&SUM, 2000, rounds, make);
        assert_eq!(reference, 512);
        assert!(slow <= 4, "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
    }

    // 2 回目には表が温まっている。最後の頁に収まるアクセスは当たり、
    // 1 バイトでもはみ出せば遅い経路で同じ fault になる。
    let base = END.checked_sub(4096).unwrap();
    for op in [0x8B, 0x89] {
        for bias in [4u32, 5] {
            let mut code = vec![op, 0x15]; // mov edx,[end-8] or mov [end-8],edx: warm the correct tag
            code.extend_from_slice(&END.checked_sub(8).unwrap().to_le_bytes());
            code.extend_from_slice(&[op, 0x04, 0xCD]); // [ecx*8+base+bias] and eax
            code.extend_from_slice(&base.checked_add(bias).unwrap().to_le_bytes());
            code.push(0xF4);
            let (ram, mut cpu) = super::harness::program(&code);
            cpu.set_reg(sake_cpu::Reg::Ecx, 511);
            cpu.set_reg(sake_cpu::Reg::Eax, 0xC0FFEEA5);
            let first = sake_cpu::decode::decode(&code, CODE).unwrap().op;
            let mut translator = eager();
            let mut kept = None;
            let mut counts = Counts { reference: 0, slow: 0, stores: 0 };
            for _ in 0..2 {
                let case = Case { ram: ram.clone(), cpu, gate: None, budget: 8, first };
                counts = compare_counts(0, case, 51, &mut translator, &mut kept).unwrap();
            }
            assert_eq!((counts.reference, counts.slow), (2, u64::from(bias == 5)));
        }
    }
}

/// データの配列の 8 バイトを XMM へ読み、同じ頁の 2048 バイト先へ書く周 (256 周)。
const SSE_COPY: [u8; 29] = [
    0xBE, 0x00, 0x30, 0x00, 0x00, // mov esi, DATA
    0xB9, 0x00, 0x01, 0x00, 0x00, // mov ecx, 256
    0xF2, 0x0F, 0x10, 0x06, // movsd xmm0, [esi]
    0xF2, 0x0F, 0x11, 0x86, 0x00, 0x08, 0x00, 0x00, // movsd [esi+2048], xmm0
    0x83, 0xC6, 0x08, // add esi, 8
    0x49, // dec ecx
    0x75, 0xEE, // jnz (movsd xmm0, [esi])
    0xF4, // hlt
];

/// 周の中の SSE の 8 バイトの読み書き (広い読み書き) も、最適化の段では頁ごとに最初の一回だけが遅い経路を通る
/// (遅い経路で答えた 8・16 バイトのアクセスの頁も表に載る: abi::fills)。
#[test]
fn an_sse_loop_over_data_takes_the_fast_path() {
    let (reference, slow) = program(&SSE_COPY, 4000, 2, eager);
    assert_eq!(reference, 512);
    assert!(slow <= 4, "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
}

/// 1・2 バイトの読み書きも当たり、頁を跨ぐ 2 バイトのアクセスは遅い経路で正しく答える。
#[test]
fn byte_and_word_accesses_take_the_fast_path_except_across_pages() {
    for (make, rounds) in TIERS {
        let (reference, slow) = program(&STRADDLE, 2000, rounds, make);
        assert_eq!(reference, 128);
        assert!((2..=12).contains(&slow), "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
    }
}

/// 自分の命令のバイトを読み (表に読み出しの側が載る)、次の命令の即値を書き換える。
const PATCH: [u8; 15] = [
    0xA0, 0x0D, 0x10, 0x00, 0x00, // mov al, [CODE + 13]
    0x04, 0x07, // add al, 7
    0xA2, 0x0D, 0x10, 0x00, 0x00, // mov [CODE + 13], al
    0xB3, 0x00, // mov bl, 0 (即値は CODE + 13)
    0xF4, // hlt
];

/// 翻訳したコードの頁は、読み出しの側が表に載っていても、書き込みは遅い経路を通る: 書き換えた
/// 即値を次の命令が使う。
#[test]
fn a_write_to_code_read_through_the_table_takes_the_slow_path() {
    for (make, rounds) in TIERS {
        let counts = program_counts(&PATCH, 100, rounds, make);
        assert_eq!((counts.reference, counts.stores), (2, 1), "書き込みは遅い経路で答える");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// 自分を書き換えるプログラムでも (翻訳したコードの頁への書き込みは遅い経路を通る)、速い経路の
    /// ブロックは参照実行器と等しい。
    #[test]
    fn fast_path_blocks_that_rewrite_their_code_run_the_same(seed in any::<u64>(), count in 1usize..48) {
        let mut translator = eager();
        let mut kept = None;
        for _ in 0..2 {
            let compared = compare(seed, case(seed, count, true), seed | 1, &mut translator, &mut kept);
            prop_assert!(compared.is_ok(), "{:?}", compared);
        }
    }
}
