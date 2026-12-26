//! 実行をまたいで残すつなぎ: API の呼び出し (境界) でホストへ戻っても、前の実行の終わりに封じた印が保たれて
//! いればつなぎ直さない。印が崩れる変更 (ホストがつないだブロックの頁を書く、つないだブロックの頁の対応が変わる、
//! 境界が変わる、印を持たないメモリ) の後は、つないだ古いブロックへ移らず参照実行器と同じに動く。
//!
//! どの試験も同じメモリを実行をまたいで使い (差分試験の `same_for` は実行ごとに元のメモリを写すので、つなぎは
//! 残らない)、参照実行器も自分のメモリで同じ順に動かす。

use proptest::prelude::*;
use sake_ordered::BTreeSet;

use sake_cpu::exec::{Bus, Exit, Gate, MemFault, Ran, run};
use sake_cpu::inst::Trap;
use sake_cpu::segmented::SegReg;
use sake_cpu::{Cpu, Reg};
use sake_guestmem::backing::{Backing, Fast, Generation, MapId, Space, Stamp};
use sake_guestmem::Page;
use sake_wasm::TargetProfile;
use sake_wasm::abi::Watch;
use sake_wasm::dispatch::Limits;

use super::harness::{CODE, DATA, GATE, Jit, Links, Ram, Wasmi, jit, program};

/// API の入口 (境界の中。命令は置かない。ホストが答える)。
const API: u32 = GATE.first;
/// 呼び出しの後に移るブロック (CODE と別の頁)。
const C: u32 = CODE + 0x1000;
/// 周の数。
const ROUNDS: u32 = 12;

/// `at` にある `len` バイトの分岐から `to` への相対の位置。
fn rel32(at: u32, len: u32, to: u32) -> [u8; 4] {
    to.wrapping_sub(at.wrapping_add(len)).to_le_bytes()
}

/// 周ごとに API (API) を呼んでから、別の頁のブロック C で EDX を足す:
///
/// ```text
/// CODE+0:  mov ecx, ROUNDS
/// CODE+5:  call API          ; 境界で止まり、ホストが戻る
/// CODE+10: jmp C
/// C:       add edx, 1 ; dec ecx ; jnz CODE+5 ; hlt
/// ```
///
/// ホストから入るのは CODE+10 で、そこから C と CODE+5 へつないで移る。
fn api_loop() -> (Ram, Cpu) {
    let [r0, r1, r2, r3] = ROUNDS.to_le_bytes();
    let [s0, s1, s2, s3] = rel32(CODE + 5, 5, API);
    let [j0, j1, j2, j3] = rel32(CODE + 10, 5, C);
    let (mut ram, cpu) = program(&[0xB9, r0, r1, r2, r3, 0xE8, s0, s1, s2, s3, 0xE9, j0, j1, j2, j3]);
    let [b0, b1, b2, b3] = rel32(C + 4, 6, CODE + 5);
    ram.store(C, &[0x83, 0xC2, 0x01, 0x49, 0x0F, 0x85, b0, b1, b2, b3, 0xF4]).unwrap();
    (ram, cpu)
}

/// API から戻る (戻り先を積みから取る)。ホストの答えとして EAX を書き、データの頁にも書く (API がゲストの構造体を
/// 埋めるのと同じく、つないだブロックの頁ではない所への書き込み)。
fn host_returns<B: Bus>(cpu: &mut Cpu, bus: &mut B, round: u32) {
    let esp = cpu.reg(Reg::Esp);
    let mut back = [0; 4];
    bus.load(esp, &mut back).unwrap();
    cpu.set_reg(Reg::Esp, esp.wrapping_add(4));
    cpu.eip = u32::from_le_bytes(back);
    cpu.set_reg(Reg::Eax, round);
    bus.store(DATA + 0x100, &round.to_le_bytes()).unwrap();
}

/// 参照実行器と統括の、同じ所から同じ順に動かす二つの組。
struct Pair<B> {
    translator: Jit,
    links: Links,
    expected: (Cpu, B),
    got: (Cpu, B),
}

impl<B: Backing + Clone + PartialEq + core::fmt::Debug> Pair<B> {
    fn new(bus: B, cpu: Cpu) -> Pair<B> {
        Pair { translator: jit(Limits::DEFAULT), links: Links::default(), expected: (cpu, bus.clone()), got: (cpu, bus) }
    }

    /// 両方を最大 `budget` 命令、境界 `gate` で動かし、同じに止まったことを確かめる。
    fn run(&mut self, gate: Option<Gate>, budget: u64) -> Ran {
        let (cpu, bus) = &mut self.expected;
        let expected = run(cpu, bus, gate, budget);
        let (cpu, bus) = &mut self.got;
        let got = self.translator.run_metered(cpu, bus, gate, budget, &mut self.links).unwrap();
        assert_eq!((got, self.got.0), (expected, self.expected.0));
        assert_eq!(self.got.1, self.expected.1);
        got
    }

    /// 置いたブロックの数 (どのブロックも一度ずつつなぐなら、つないだ回数はこれ以下)。
    fn blocks(&self) -> u64 {
        u64::try_from(self.translator.blocks()).unwrap()
    }

    /// 両方のメモリと CPU に同じことをする。
    fn both(&mut self, mut change: impl FnMut(&mut Cpu, &mut B)) {
        change(&mut self.expected.0, &mut self.expected.1);
        change(&mut self.got.0, &mut self.got.1);
    }

    /// API の呼び出しごとに戻り、`between` (周の番号) をしてから続け、終わりまで動かす。周の数を返す。
    fn api_rounds(&mut self, gate: Option<Gate>, mut between: impl FnMut(&mut Pair<B>, u32)) -> u32 {
        let mut round = 0u32;
        loop {
            let ran = self.run(gate, 1000);
            match ran.exit {
                Exit::Gate(API) => {
                    round = round.checked_add(1).unwrap();
                    self.both(|cpu, bus| host_returns(cpu, bus, round));
                    between(self, round);
                }
                Exit::Trap(Trap::Privileged) => return round,
                other @ (Exit::Budget | Exit::Gate(_) | Exit::Fault(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_)) => panic!("{other:?}"),
            }
        }
    }
}

/// API の呼び出しのたびにホストへ戻っても、どのブロックも一度ずつしかつながない
/// (ホストがデータの頁を書いても、つないだブロックの頁ではないので残す)。
#[test]
fn links_survive_between_runs_until_what_they_rely_on_changes() {
    let (ram, cpu) = api_loop();
    let mut pair = Pair::new(ram, cpu);
    let rounds = pair.api_rounds(Some(GATE), |_, _| {});
    assert_eq!(rounds, ROUNDS);
    assert_eq!(pair.got.0.reg(Reg::Edx), ROUNDS);
    assert!(pair.links.0 <= pair.blocks(), "つないだ回数 {} が置いたブロック {} より多い (API から戻るたびにつなぎ直している)", pair.links.0, pair.blocks());
}

/// 印を持たないメモリでは封じず、実行のたびにつなぎ直す (対応が変わったかを知る手立てが無い)。
#[test]
fn a_memory_without_a_stamp_relinks_every_run() {
    let (mut ram, cpu) = api_loop();
    ram.stampless = true;
    let mut pair = Pair::new(ram, cpu);
    assert_eq!(pair.api_rounds(Some(GATE), |_, _| {}), ROUNDS);
    assert!(pair.links.0 >= u64::from(ROUNDS), "つないだ回数 {}", pair.links.0);
}

/// API の間にホストが C の即値を書き換えると (入口のブロック CODE+10 の頁は変わらない)、つないだ古い C へ
/// 移らずに新しい即値で足す。
#[test]
fn a_host_write_to_a_linked_block_between_runs_runs_the_new_code() {
    let (ram, cpu) = api_loop();
    let mut pair = Pair::new(ram, cpu);
    pair.api_rounds(Some(GATE), |pair, round| {
        if round == 4 {
            pair.both(|_, bus| bus.store(C + 2, &[7]).unwrap());
        }
    });
    // 4 周目の API の後の足し算から 7 ずつ。
    assert_eq!(pair.got.0.reg(Reg::Edx), 3 + 7 * (ROUNDS - 3));
}

/// 境界が変わったら、前の実行でつないだブロックでも境界の中へは移らない。入口のブロックが新しい境界で訳して
/// あって (入口で捨てられず、つなぎも外れない)、つないだ先が前の境界で訳してあっても。
///
/// 1. 境界 C で CODE+10 から: CODE+10 を境界 C で置き、C で止まる。
/// 2. 境界 GATE で C から: C と CODE+5 を境界 GATE で置いてつなぎ、API で止まる。
/// 3. 境界 C で CODE+10 から: CODE+10 は境界 C のまま入口で使えるので、つないである C へ移れば境界を越える。
#[test]
fn a_new_gate_stops_blocks_linked_before_it() {
    let (ram, cpu) = api_loop();
    let mut pair = Pair::new(ram, cpu);
    pair.translator = Jit::new(Wasmi::new().unwrap(), TargetProfile { translate_after: 0, ..TargetProfile::BASELINE }, Limits::DEFAULT);
    let at_c = Gate { first: C, last: C };
    pair.both(|cpu, _| cpu.eip = CODE + 10);
    assert_eq!(pair.run(Some(at_c), 1000).exit, Exit::Gate(C));
    assert_eq!(pair.run(Some(GATE), 1000).exit, Exit::Gate(API));
    pair.both(|cpu, bus| host_returns(cpu, bus, 1));
    assert!(pair.links.0 > 0);
    let ran = pair.run(Some(at_c), 1000);
    assert_eq!((ran.exit, pair.got.0.eip), (Exit::Gate(C), C));
}

/// 頁ごとに対応を変えられるメモリ: [`Remap::remap`] で頁の中身を書かずに差し替え (別の実体を対応づけたのと同じ)、
/// その頁の対応の識別と、メモリ全体の対応の世代を変える。
#[derive(Clone, Debug, PartialEq)]
struct Remap {
    ram: Ram,
    /// 対応の世代 (差し替えるたびに進む)。
    maps: u64,
    /// 差し替えた頁と、そのときの対応の世代。
    moved: BTreeSet<(u32, u64)>,
}

impl Remap {
    /// 頁 `addr` の中身を `bytes` (`addr` から) に差し替える。書き込みとしては数えない。
    fn remap(&mut self, addr: u32, bytes: &[u8]) {
        self.maps = self.maps.checked_add(1).unwrap();
        let page = addr >> sake_guestmem::PAGE_BITS;
        self.moved.retain(|(known, _)| *known != page);
        self.moved.insert((page, self.maps));
        // 内容の並びは CODE から始まる。
        let at = usize::try_from(addr.checked_sub(CODE).unwrap()).unwrap();
        self.ram.mem.bytes[at..at.checked_add(bytes.len()).unwrap()].copy_from_slice(bytes);
    }
}

impl Bus for Remap {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.ram.store(addr, data)
    }
}

impl Backing for Remap {
    fn generation(&self, page: Page) -> Generation {
        Generation { map: self.mapping(page), contents: self.ram.generation(page).contents }
    }

    fn mapping(&self, page: Page) -> MapId {
        match self.moved.iter().find(|(known, _)| *known == page.number()) {
            Some((_, when)) => MapId::Page { backing: *when, offset: 0, prot: 7 },
            None => self.ram.mapping(page),
        }
    }

    fn space(&self) -> Space {
        self.ram.space()
    }

    fn stamp(&self) -> Option<Stamp> {
        self.ram.stamp().map(|stamp| Stamp { map: (stamp.map.0, self.maps), ..stamp })
    }

    fn watch(&mut self, page: Page) {
        self.ram.watch(page);
    }

    fn unwatch(&mut self) {
        self.ram.unwatch();
    }

    fn watch_epoch(&self) -> u64 {
        self.ram.watch_epoch()
    }

    fn fast(&self) -> Option<Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) -> sake_guestmem::backing::Filled {
        sake_guestmem::backing::Filled::Any
    }

    fn protect_code(&mut self, page: Page) -> bool {
        self.ram.protect_code(page)
    }

    fn release_code(&mut self) {}
}

/// API の間に C の頁の対応が変わって中身が変われば (書き込みではないので見張りは進まない)、つないだ古い C へ
/// 移らない。つないだブロックの頁でない頁 (データの頁) の対応が変わっても、つなぎは残す。
#[test]
fn a_remapped_linked_block_between_runs_runs_the_new_code() {
    let (ram, cpu) = api_loop();
    let mut pair = Pair::new(Remap { ram, maps: 0, moved: BTreeSet::new() }, cpu);
    pair.api_rounds(Some(GATE), |pair, round| {
        if round == 2 {
            pair.both(|_, bus| bus.remap(DATA + 0x200, &[1, 2, 3]));
        }
    });
    assert_eq!(pair.got.0.reg(Reg::Edx), ROUNDS);
    assert!(pair.links.0 <= pair.blocks(), "データの頁の対応が変わっただけでつなぎ直した ({} 回)", pair.links.0);

    let (ram, cpu) = api_loop();
    let mut pair = Pair::new(Remap { ram, maps: 0, moved: BTreeSet::new() }, cpu);
    pair.api_rounds(Some(GATE), |pair, round| {
        if round == 5 {
            pair.both(|_, bus| bus.remap(C + 2, &[9]));
        }
    });
    assert_eq!(pair.got.0.reg(Reg::Edx), 4 + 9 * (ROUNDS - 4));
}

/// 空のセグメントを通した読み書きは、どの段でも #GP になる。一つのブロックを翻訳した後でセレクタが空になっても、空でなく
/// なっても、翻訳し直して参照実行器と同じに動く (翻訳したコードはセグメントが空かを調べない)。空のセグメントに触れるのが
/// 入口のブロックでも、入口から分岐でつながるブロックでも同じ。
#[test]
fn an_access_through_an_empty_segment_faults_in_every_tier() {
    // inc edx ; mov eax, gs:[8] ; dec ecx ; jnz CODE ; hlt
    let entry: &[u8] = &[0x42, 0x65, 0xA1, 8, 0, 0, 0, 0x49, 0x75, 0xF6, 0xF4];
    // inc edx ; cmp ecx, 1 ; jnz L ; mov eax, gs:[8] ; L: dec ecx ; jnz CODE ; hlt (触れるのは最適化の段に上がった後の最後の一周)
    let joined: &[u8] = &[0x42, 0x83, 0xF9, 1, 0x75, 6, 0x65, 0xA1, 8, 0, 0, 0, 0x49, 0x75, 0xF1, 0xF4];
    for code in [entry, joined] {
        let (mut ram, mut start) = program(code);
        ram.store(DATA + 8, &[1, 2, 3, 4]).unwrap();
        start.set_segment(SegReg::Gs, 0x63, DATA);
        for profile in [TargetProfile::BASELINE, TargetProfile::OPTIMIZING] {
            let mut translator: Jit = Jit::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT);
            for (round, selector) in [0x63u16, 0, 0x63, 3, 0x2B].into_iter().enumerate() {
                let mut cpu = start;
                cpu.set_reg(Reg::Ecx, 40);
                cpu.set_segment(SegReg::Gs, selector, DATA);
                let (mut want, mut memory, mut actual) = (cpu, ram.clone(), ram.clone());
                let reference = run(&mut want, &mut memory, None, 1000);
                let ran = translator.run(&mut cpu, &mut actual, None, 1000).unwrap();
                assert_eq!((ran, cpu), (reference, want), "{code:x?} {profile:?} {round}");
                assert_eq!(ran.exit, Exit::Trap(if selector <= 3 { Trap::Protection } else { Trap::Privileged }), "{code:x?} {profile:?} {round}");
            }
        }
    }
}

proptest! {
    /// 見張る頁は、書かれるか対応が変わったときだけ変わったと答える (見張らない頁の変更では変わらない)。
    #[test]
    fn a_watch_sees_changes_of_its_own_pages(first in 0u32..4, second in prop::option::of(0u32..4), changed in 0u32..4, moves in any::<bool>()) {
        let addr = |page: u32| CODE.saturating_add(page << sake_guestmem::PAGE_BITS);
        let mut bus = Remap { ram: Ram::new(true), maps: 0, moved: BTreeSet::new() };
        let held: Vec<(Page, Generation)> = core::iter::once(first).chain(second).map(|page| Page::of(addr(page))).map(|page| (page, bus.generation(page))).collect();
        let watch = Watch::new(&held).expect("一つか二つの頁");
        prop_assert!(!watch.changed(&bus));
        prop_assert_eq!(watch.mappings().collect::<Vec<_>>(), held.iter().map(|(page, generation)| (*page, generation.map)).collect::<Vec<_>>());
        if moves {
            bus.remap(addr(changed), &[0x90]);
        } else {
            prop_assert!(bus.store(addr(changed), &[0x90]).is_ok());
        }
        prop_assert_eq!(watch.changed(&bus), first == changed || second == Some(changed));
    }
}
