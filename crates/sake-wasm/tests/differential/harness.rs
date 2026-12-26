//! 差分試験の道具: メモリ、無作為な場合、比べ方。実行器は sake-wasmi (wasmi の上)。

use sake_cpu::decode::decode;
use sake_cpu::exec::{Bus, Gate, MemFault, Ran, run};
use sake_cpu::inst::Op;
use sake_cpu::{Cpu, Reg};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_guestmem::backing::Backing;
use sake_guestmem::backing::Generation;
use sake_guestmem::PAGE_BITS;
use sake_guestmem::backing::Space;
use sake_guestmem::backing::Stamp;
pub(super) use sake_wasmi::Wasmi;

pub(super) use sake_harness::{CODE, DATA, Rng};
use sake_harness::{entry, instruction_bytes};
pub(super) const GATE: Gate = Gate { first: 0x2F00, last: 0x2FFF };

// 試験のメモリの頁と、翻訳の世代の頁は同じ大きさ。
const _: () = assert!(sake_harness::PAGE_BITS == PAGE_BITS);

/// 差分試験のメモリ ([`sake_harness::Ram`]) に、メモリの識別 ([`Backing::space`]) を足したもの。
/// 頁ごとの世代は、書き込みのたびに増える。見張りの世代 ([`Backing::watch_epoch`]) は、見張った頁 ([`Backing::watch`]) の
/// 世代が増えた書き込み (別名の頁から含む) と、見張りの集まりが変わるたびに進む。比べるのは内容と識別だけ (見張りは翻訳の側の都合)。
#[derive(Clone, Debug)]
pub(super) struct Ram {
    pub(super) mem: sake_harness::Ram,
    /// メモリの識別。
    pub(super) space: u64,
    /// 真なら印を持たないメモリ ([`Backing::stamp`] が `None`。統括はいつも頁の世代を数え直す)。
    pub(super) stampless: bool,
    watched: sake_ordered::BTreeSet<u32>,
    watch_epoch: u64,
}

impl PartialEq for Ram {
    fn eq(&self, other: &Ram) -> bool {
        self.mem == other.mem && self.space == other.space
    }
}

impl Eq for Ram {}

impl std::ops::Deref for Ram {
    type Target = sake_harness::Ram;

    fn deref(&self) -> &sake_harness::Ram {
        &self.mem
    }
}

impl std::ops::DerefMut for Ram {
    fn deref_mut(&mut self) -> &mut sake_harness::Ram {
        &mut self.mem
    }
}

/// CODE の頁の別名の頁。
pub(super) const ALIAS: u32 = 0x6000;

impl Backing for Ram {
    fn generation(&self, page: sake_guestmem::Page) -> Generation {
        Generation { map: sake_guestmem::backing::MapId::Space(0), contents: self.mem.generation(page.number()) }
    }

    fn mapping(&self, _: sake_guestmem::Page) -> sake_guestmem::backing::MapId {
        sake_guestmem::backing::MapId::Space(0)
    }

    fn space(&self) -> Space {
        Space(self.space, 0)
    }

    /// 対応は変わらないので、印は書き込みの世代を進めた回数の和だけ (印を持たないメモリなら `None`)。
    fn stamp(&self) -> Option<Stamp> {
        (!self.stampless).then(|| Stamp { map: (self.space, 0), contents: self.mem.advanced() })
    }

    fn watch(&mut self, page: sake_guestmem::Page) {
        if self.watched.insert(page.number()) {
            self.watch_epoch = self.watch_epoch.wrapping_add(1);
        }
    }

    fn unwatch(&mut self) {
        if !self.watched.is_empty() {
            self.watched.clear();
            self.watch_epoch = self.watch_epoch.wrapping_add(1);
        }
    }

    fn watch_epoch(&self) -> u64 {
        self.watch_epoch
    }

    /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
    fn fast(&self) -> Option<sake_guestmem::backing::Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) -> sake_guestmem::backing::Filled {
        sake_guestmem::backing::Filled::Any
    }

    /// 表が無いので、どの頁も速い経路で書かれない。
    fn protect_code(&mut self, _: sake_guestmem::Page) -> bool {
        true
    }

    fn release_code(&mut self) {}
}

impl Ram {
    /// 全て 0 のメモリ。
    pub(super) fn new(code_writable: bool) -> Ram {
        Ram { mem: sake_harness::Ram::new(code_writable), space: 0, stampless: false, watched: sake_ordered::BTreeSet::new(), watch_epoch: 0 }
    }

    /// `addr` の頁の世代。
    pub(super) fn generation_of(&self, addr: u32) -> Generation {
        self.generation(sake_guestmem::Page::of(addr))
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.mem.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.mem.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let before: Vec<u64> = self.watched.iter().map(|page| self.mem.generation(*page)).collect();
        let stored = self.mem.store(addr, data);
        let hit = self.watched.iter().zip(before).any(|(page, generation)| self.mem.generation(*page) != generation);
        if hit {
            self.watch_epoch = self.watch_epoch.wrapping_add(1);
        }
        stored
    }
}

/// 解読できる命令一つ (接頭辞・2 バイトの命令・ModRM を偏らせる)。
pub(super) fn instruction(rng: &mut Rng) -> (Vec<u8>, Op) {
    loop {
        let mut bytes = instruction_bytes(rng, &[0x66, 0x67, 0xF3, 0xF2, 0x64, 0x65, 0x2E, 0x3E], 4);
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
    let mut rng = Rng::new(seed);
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
    let cpu = entry(&mut rng, rewrite, true);
    let gate = (rng.below(2) == 0).then_some(GATE);
    Case { ram, cpu, gate, budget: rng.below(300).checked_add(1).unwrap(), first: first.unwrap() }
}

/// 種 `seed` から、SSE の命令を最大 `count` 個並べた場合 ([`sake_harness::sse_program`]・[`sake_harness::sse_entry`]):
/// 特別な浮動小数点の値・MXCSR の隠しと丸め・揃っていない番地・頁とメモリの終わりを跨ぐアクセスを含む。最後は
/// 先頭へ戻る分岐 (同じ命令を何周もして、最適化の段の周の繰り返しを通る)。
pub(super) fn sse_case(seed: u64, count: usize) -> Case {
    looping_case(seed, count, sake_harness::sse_program, sake_harness::sse_entry)
}

/// 種 `seed` の、`count` 個の x87 の命令の列 (先頭へ戻って何周もする) の場合 ([`sake_harness::x87_program`]・[`sake_harness::x87_entry`])。
pub(super) fn x87_case(seed: u64, count: usize) -> Case {
    looping_case(seed, count, sake_harness::x87_program, sake_harness::x87_entry)
}

/// 種 `seed` の、x87 と MMX の命令を混ぜた列 (先頭へ戻って何周もする) の場合 ([`sake_harness::mmx_program`]・[`sake_harness::x87_entry`])。
pub(super) fn mmx_case(seed: u64, count: usize) -> Case {
    looping_case(seed, count, sake_harness::mmx_program, sake_harness::x87_entry)
}

/// 種 `seed` の、MMX の命令だけの列 (先頭へ戻って何周もする) の場合 ([`sake_harness::mmx_run`]・[`sake_harness::mmx_entry`])。
pub(super) fn mmx_only_case(seed: u64, count: usize) -> Case {
    looping_case(seed, count, sake_harness::mmx_run, sake_harness::mmx_entry)
}

/// 種 `seed` の、MMX と XMM の間の変換の列 (先頭へ戻って何周もする) の場合 ([`sake_harness::mmx_conversion_program`])。
pub(super) fn conversion_case(seed: u64, count: usize) -> Case {
    looping_case(seed, count, sake_harness::mmx_conversion_program, sake_harness::mmx_conversion_entry)
}

/// 種 `seed` で `program` の `count` 個の命令の列に先頭へ戻る分岐を足し、`entry` の入口の状態にした場合。
fn looping_case(seed: u64, count: usize, program: fn(&mut Rng, usize) -> Vec<u8>, entry: fn(&mut Rng, &mut sake_harness::Ram, &[u8]) -> sake_cpu::Cpu) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = Ram::new(false);
    let code = sake_harness::looping(program(&mut rng, count));
    let cpu = entry(&mut rng, &mut ram, &code);
    let first = sake_cpu::decode::decode(&code, CODE).map(|inst| inst.op).unwrap();
    Case { ram, cpu, gate: None, budget: rng.below(200).checked_add(1).unwrap(), first }
}

/// 翻訳の統括。
pub(super) type Jit = Translator<Wasmi, sake_wasmi::Block>;

/// 上限 `limits` の、baseline の統括。
pub(super) fn jit(limits: Limits) -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile::BASELINE, limits)
}

/// 一度走ったら最適化の段へ上げる統括。
pub(super) fn eager() -> Jit {
    tiered(1, 0)
}

/// 入口へ `cold` 回入るまで参照実行器で走らせ、`runs` 回走ったブロックを最適化の段へ上げる統括。
pub(super) fn tiered(runs: u32, cold: u32) -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile { tiering: sake_wasm::Tiering::After(runs), translate_after: cold, batch_after: cold, ..TargetProfile::BASELINE }, Limits::DEFAULT)
}

/// 初めから最適化の段で翻訳する統括 (製品の形 [`TargetProfile::OPTIMIZING`] から、冷たい入口を数えない)。
pub(super) fn direct() -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile { translate_after: 0, ..TargetProfile::OPTIMIZING }, Limits::DEFAULT)
}

/// コードの領域へ書ける、`code` を CODE に置いたメモリと、ESP がデータの領域を指す CPU。
pub(super) fn program(code: &[u8]) -> (Ram, Cpu) {
    let mut ram = Ram::new(true);
    ram.store(CODE, code).unwrap();
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, DATA.checked_add(0x1000).unwrap());
    (ram, cpu)
}

/// 毎回新しい番地へ飛ぶループ: `mov esi, 飛び先-5; head: add esi, 5; jmp esi`。飛び先 (CODE+0x100 から 5 バイトごとに
/// `stubs` 個) はどれも `jmp head`。メモリ、CPU、head の番地と、ループを一周ずつ回り切る実行量を返す。
pub(super) fn stub_loop(stubs: u32) -> (Ram, Cpu, u32, u64) {
    let head = CODE.checked_add(5).unwrap();
    let first = CODE.checked_add(0x100).unwrap();
    let mut code = vec![0xBE];
    code.extend(first.checked_sub(5).unwrap().to_le_bytes());
    code.extend([0x83, 0xC6, 0x05, 0xFF, 0xE6]);
    let (mut ram, cpu) = program(&code);
    for index in 0..stubs {
        let at = first.checked_add(index.checked_mul(5).unwrap()).unwrap();
        let mut stub = vec![0xE9];
        stub.extend(head.wrapping_sub(at.wrapping_add(5)).to_le_bytes());
        ram.store(at, &stub).unwrap();
    }
    (ram, cpu, head, u64::from(stubs).checked_mul(3).unwrap().checked_add(1).unwrap())
}

/// 参照実行器と統括で `ram` の上を `cpu` から (最大 100 命令) 実行し、終わり方・CPU・メモリが
/// 同じであることを確かめる。終わり方と、実行した後の CPU を返す。
pub(super) fn same(translator: &mut Jit, ram: &Ram, cpu: Cpu, gate: Option<Gate>) -> (Ran, Cpu) {
    same_for(translator, ram, cpu, gate, 100)
}

/// [`same`] を、最大 `budget` 命令で。
pub(super) fn same_for<E: sake_wasm::dispatch::Engine<Module = M>, M>(translator: &mut Translator<E, M>, ram: &Ram, cpu: Cpu, gate: Option<Gate>, budget: u64) -> (Ran, Cpu)
where
    E::Error: core::fmt::Debug,
{
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = run(&mut expected_cpu, &mut expected_ram, gate, budget);
    let (mut got_cpu, mut got_ram) = (cpu, ram.clone());
    let got = translator.run(&mut got_cpu, &mut got_ram, gate, budget).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu), "実行量 {budget}");
    assert_eq!(got_ram, expected_ram, "実行量 {budget}");
    (got, got_cpu)
}

/// 読み込んだブロック `module` (範囲 `code`) を状態 `cpu`・メモリ `ram` から実行量 `budget` で呼んだ結果が、参照実行器と
/// 同じ状態・メモリ・命令の数で、参照実行器が実行量で止まれば Next、失敗すれば Fault を返す (`what` は違ったときに書く
/// 場合の名前)。参照実行器の止まり方と呼んだ結果を返す。
pub(super) fn called_like_the_reference<E: sake_wasm::dispatch::Engine>(engine: &mut E, module: &E::Module, code: sake_wasm::abi::Running, cpu: Cpu, ram: &Ram, budget: u64, what: &str) -> (sake_cpu::exec::Exit, sake_wasm::dispatch::Called)
where
    E::Error: core::fmt::Debug,
{
    use sake_cpu::exec::Exit;
    use sake_wasm::abi::Code;
    let (mut expected, mut memory) = (cpu, ram.clone());
    let reference = run(&mut expected, &mut memory, None, budget);
    let (mut got, mut actual) = (cpu, ram.clone());
    let request = sake_wasm::abi::Run { budget, sync: sake_wasm::abi::Sync::INTEGER };
    let called = engine.call(module, &mut got, &mut actual, request, code, &sake_wasm::dispatch::Chain::default()).unwrap();
    let (want, fault) = match reference.exit {
        Exit::Budget => (Code::Next, None),
        Exit::Fault(fault) => (Code::Fault, Some(fault)),
        Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => panic!("{what}: 参照実行器の止まり方 {:?}", reference.exit),
    };
    assert_eq!((called.code, called.steps, called.fault), (want.number(), reference.steps, fault), "{what}");
    assert_eq!((got, actual), (expected, memory), "{what}");
    (reference.exit, called)
}

/// 参照実行器と baseline で実行して比べる。
pub(super) fn compare(seed: u64, count: usize, rewrite: bool, translator: &mut Jit) -> Result<(), String> {
    compare_case(seed, case(seed, count, rewrite), translator)
}

/// 場合 `case` を参照実行器と baseline で実行して比べる。
pub(super) fn compare_case<E: sake_wasm::dispatch::Engine<Module = M>, M>(seed: u64, case: Case, translator: &mut Translator<E, M>) -> Result<(), String>
where
    E::Error: core::fmt::Debug,
{
    let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
    let expected = run(&mut cpu, &mut ram, case.gate, case.budget);
    let (mut cpu2, mut ram2) = (case.cpu, case.ram);
    let got = translator.run(&mut cpu2, &mut ram2, case.gate, case.budget).map_err(|error| format!("種 {seed}: {error:?}"))?;
    if (expected, cpu) != (got, cpu2) || ram != ram2 {
        return Err(format!("種 {seed} (最初の命令 {:?}): 参照 {expected:?} {cpu:?}、baseline {got:?} {cpu2:?}、メモリの一致 {}", case.first, ram == ram2));
    }
    Ok(())
}

/// 段 [`sake_meter::Phase::Link`] に入った回数を数える計測器。
#[derive(Default)]
pub(super) struct Links(pub(super) u64);

impl sake_meter::Meter for Links {
    fn enter(&mut self, frame: sake_meter::Frame) -> sake_meter::Open {
        if frame == sake_meter::Frame::Phase(sake_meter::Phase::Link) {
            self.0 = self.0.saturating_add(1);
        }
        sake_meter::Open::at(0)
    }

    fn leave(&mut self, _open: sake_meter::Open) {}

    fn steps(&mut self, _steps: u64) {}

    fn sampling(&self) -> Option<core::num::NonZeroU64> {
        None
    }

    fn module(&mut self, _name: &str, _at: core::ops::Range<u32>) {}

    fn symbol(&mut self, _addr: u32, _name: &str) {}

    fn event(&mut self, _at_ns: u64, _event: sake_meter::Event) {}

    fn block(&mut self, _run: sake_meter::BlockRun) {}

    fn wants_args(&mut self, _module: &str, _name: &str) -> bool {
        false
    }

    fn missing(&mut self, _module: &str, _symbol: &str, _called: bool) {}

    fn stat(&mut self, _key: &'static str, _value: u64) {}
}


/// Read a generated comparison module, checking literal zero is not passed
/// to a binary equality and at least one eqz is present.
pub(super) fn assert_eqz(wasm: &[u8], wide: bool) {
    use wasmparser::{Operator, Parser, Payload};
    let mut saw_eqz = false;
    for payload in Parser::new(0).parse_all(wasm) {
        let Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
        let mut reader = body.get_operators_reader().unwrap();
        let mut zero = false;
        while !reader.eof() {
            let op = reader.read().unwrap();
            let (literal_zero, equality, unary) = if wide {
                (matches!(op, Operator::I64Const { value: 0 }), matches!(op, Operator::I64Eq), matches!(op, Operator::I64Eqz))
            } else {
                (matches!(op, Operator::I32Const { value: 0 }), matches!(op, Operator::I32Eq), matches!(op, Operator::I32Eqz))
            };
            assert!(!(zero && equality), "zero equality must use eqz");
            saw_eqz |= unary;
            zero = literal_zero;
        }
    }
    assert!(saw_eqz);
}
