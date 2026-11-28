//! sake-wasmi: 翻訳したブロック ([`sake_wasm`]) を Wasm の解釈器 wasmi で動かす実行器
//! ([`sake_wasm::dispatch::Engine`] の実装)。
//!
//! メモリの import (`load`・`store`) は、呼び出しを中断して返り ([`wasmi`] の再開できる
//! 呼び出し)、ここでゲストのメモリ (`Bus`) で答えてから再開する。ゲストのメモリを wasmi の
//! 記憶に預けないので、どんな寿命の `Bus` でも動かせる。演算の import は
//! [`sake_wasm::helpers::call`] がその場で答える。読み込む module は全て wasmparser で検証する。
//! 速い経路の表は、呼び出しの初めと、表に載せた後ごとに `env.guest` の先頭へ写す (表を変えるのは
//! ホストだけなので、写しはいつも同じ内容)。ゲストのメモリの領域は `env.guest` の [`REGION_AT`] から。
//! つなぎの表は Store の中の funcref の表で、それを import するのはつなぎの module
//! ([`sake_wasm::chain`]) だけである。ブロックはその `env.chain` を末尾呼び出しし、`chain` が
//! 末尾呼び出し (`return_call_indirect`、wasmi では既定で使える) で表の中のブロックへ移る。

use core::cell::RefCell;
use core::fmt;
use std::rc::Rc;

use sake_cpu::Cpu;
use sake_cpu::exec::MemFault;
use sake_wasm::abi::{self, Import, LINK_SLOTS, LINK_TAGS, RUNNING, Running, SCRATCH, STATE_LEN, Stored};
use sake_wasm::dispatch::{Backing, Called, Chain, Engine};
use sake_wasm::helpers::{self, BadCall};
use sake_wasm::region::{Region, RegionFull};
pub use wasmi::Instance;
use wasmi::{Caller, Error, FuncType, Linker, Memory, MemoryType, Module, Nullable, Ref, RefType, Store, Table, TableType, TypedResumableCall, Val, ValType};

/// 中断して答えるメモリのアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Access {
    load: bool,
    addr: u32,
    len: u32,
}

impl fmt::Display for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:#x} {}", if self.load { "load" } else { "store" }, self.addr, self.len)
    }
}

impl core::error::Error for Access {}

impl wasmi::errors::HostError for Access {}

/// 実行器の失敗。
#[derive(Debug)]
pub enum Failure {
    /// 生成した module が検証を通らない。
    Invalid(String),
    /// wasmi の失敗 (読み込み・実行の中のトラップ)。
    Wasmi(Error),
    /// import の呼び出しが約束に合わない。
    BadCall(BadCall),
    /// 状態の記憶が読めない。
    State,
    /// つなぎの表の欄を空にできなかった。
    Unlink,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        Failure::Wasmi(error)
    }
}

impl From<wasmi::errors::LinkerError> for Failure {
    fn from(error: wasmi::errors::LinkerError) -> Failure {
        Failure::Wasmi(Error::from(error))
    }
}

/// wasmi の上の実行器。
///
/// 読み込んだ module は wasmi の Store (と Engine) が持ち、一つずつは解放できない。そこで、返されて
/// いない module が無くなったら Store と Engine を作り直して全てを解放する。持っているバイト数
/// ([`Engine::held`]) は、作り直してから読み込んだ module の合計である (返された分も含む)。
pub struct Wasmi {
    engine: wasmi::Engine,
    linker: Linker<()>,
    /// Store と、ゲストのメモリの領域 (`env.guest`)。領域 ([`Engine::region`]) と分け合う。
    shared: Rc<RefCell<Shared>>,
    /// 状態の記憶 `env.state`。
    memory: Memory,
    /// つなぎの表 `env.links`。
    links: Table,
    /// 関数を置いた欄 (外すときに空にする)。
    linked: Vec<u32>,
    /// つなぎを外せなかった (以後は呼ばない)。
    broken: bool,
    /// 返されていない module の数。
    live: usize,
    /// 作り直してから読み込んだ module の Wasm のバイト数。
    held: usize,
}

/// wasmi の Store と、その中のゲストのメモリの領域の記憶。
struct Shared {
    store: Store<()>,
    /// `env.guest`: 先頭の [`REGION_AT`] バイトは速い経路の表の写し、その後が領域。
    guest: Memory,
}

/// `env.guest` の中の領域の始まり (その前に速い経路の表の写しを置く)。
const REGION_AT: u64 = 1 << 16;
/// Wasm の記憶の頁の大きさ。
const WASM_PAGE: u64 = 1 << 16;
/// 表の写しのバイト数 (`env.guest` の先頭から)。
const TABLE_BYTES: usize = abi::TLB_WORDS * 4;
const _: () = assert!(TABLE_BYTES <= 1 << 16, "表の写しは領域の前に収める (REGION_AT)");

/// [`Shared`] の中の領域 ([`Region`])。
struct WasmiRegion {
    shared: Rc<RefCell<Shared>>,
}

impl WasmiRegion {
    /// 領域の `at` から `len` バイトの、`env.guest` の中の範囲。
    fn span(shared: &Shared, at: u64, len: usize) -> Option<core::ops::Range<usize>> {
        let start = usize::try_from(REGION_AT.checked_add(at)?).ok()?;
        let end = start.checked_add(len)?;
        (end <= shared.guest.data(&shared.store).len()).then_some(start..end)
    }
}

impl Region for WasmiRegion {
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| RegionFull)?;
        let Shared { store, guest } = &mut *shared;
        let have = u64::try_from(guest.data(&*store).len()).map_err(|_| RegionFull)?;
        let want = REGION_AT.checked_add(len).ok_or(RegionFull)?;
        if want > have {
            let pages = want.saturating_sub(have).div_ceil(WASM_PAGE);
            guest.grow(&mut *store, pages).map_err(|_| RegionFull)?;
        }
        Ok(())
    }

    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        let Ok(shared) = self.shared.try_borrow() else { return false };
        let Some(range) = Self::span(&shared, at, out.len()) else { return false };
        shared.guest.data(&shared.store).get(range).is_some_and(|bytes| {
            out.copy_from_slice(bytes);
            true
        })
    }

    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let Ok(mut shared) = self.shared.try_borrow_mut() else { return false };
        let Some(range) = Self::span(&shared, at, data.len()) else { return false };
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(store).get_mut(range).is_some_and(|bytes| {
            bytes.copy_from_slice(data);
            true
        })
    }

    fn zero(&mut self, at: u64, len: u64) -> bool {
        let Ok(mut shared) = self.shared.try_borrow_mut() else { return false };
        let Some(range) = usize::try_from(len).ok().and_then(|len| Self::span(&shared, at, len)) else { return false };
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(store).get_mut(range).is_some_and(|bytes| {
            bytes.fill(0);
            true
        })
    }

    fn base(&self) -> u32 {
        u32::try_from(REGION_AT).unwrap_or(0)
    }
}

/// `value` を i32 として読む。
fn int(value: &Val) -> Result<i32, Error> {
    value.i32().ok_or_else(|| Error::new("i32 でない引数"))
}

fn arith(import: Import, params: &[Val], results: &mut [Val]) -> Result<(), Error> {
    let mut args = [0i32; helpers::MAX_ARGS];
    for (slot, value) in args.iter_mut().zip(params) {
        *slot = int(value)?;
    }
    let mut out = [0i32; helpers::MAX_RESULTS];
    let given = args.get(..params.len()).ok_or_else(|| Error::new("引数が多すぎる"))?;
    let wanted = out.get_mut(..results.len()).ok_or_else(|| Error::new("結果が多すぎる"))?;
    helpers::call(import, given, wanted).map_err(|bad| Error::new(format!("{bad:?}")))?;
    for (slot, value) in results.iter_mut().zip(out) {
        *slot = Val::I32(value);
    }
    Ok(())
}

fn suspend(load: bool, params: &[Val]) -> Result<(), Error> {
    let [addr, len] = params else { return Err(Error::new("メモリの import の引数の数")) };
    let len = u32::try_from(int(len)?).map_err(|_| Error::new("負の長さ"))?;
    Err(Error::host(Access { load, addr: int(addr)?.cast_unsigned(), len }))
}

/// 新しい Store の上の実行器の部品。
struct Parts {
    engine: wasmi::Engine,
    linker: Linker<()>,
    memory: Memory,
    links: Table,
    shared: Shared,
}

/// 新しい Store と、内容が `guest_bytes` (`env.guest` の先頭から) の `env.guest` と、import を全て
/// 定義した linker。
fn build(guest_bytes: &[u8]) -> Result<Parts, Failure> {
    let engine = wasmi::Engine::default();
    let mut store = Store::new(&engine, ());
    let memory = Memory::new(&mut store, MemoryType::new(1, None))?;
    let pages = u64::try_from(guest_bytes.len()).map_err(|_| Failure::State)?.div_ceil(WASM_PAGE).max(REGION_AT / WASM_PAGE);
    let guest = Memory::new(&mut store, MemoryType::new(u32::try_from(pages).map_err(|_| Failure::State)?, None))?;
    guest.data_mut(&mut store).get_mut(..guest_bytes.len()).ok_or(Failure::State)?.copy_from_slice(guest_bytes);
    let mut linker = Linker::new(&engine);
    linker.define("env", "state", memory)?;
    linker.define("env", "guest", guest)?;
    let links = Table::new(&mut store, TableType::new(RefType::Func, LINK_SLOTS, Some(LINK_SLOTS)), Ref::Func(Nullable::Null))?;
    // 表を import するのはつなぎの module だけ。ブロックはその `chain` を import する。
    let mut chaining = Linker::new(&engine);
    chaining.define("env", "state", memory)?;
    chaining.define("env", "links", links)?;
    let chain = chaining.instantiate_and_start(&mut store, &Module::new(&engine, sake_wasm::chain::module())?)?;
    linker.define("env", sake_wasm::chain::EXPORT, chain.get_func(&store, sake_wasm::chain::EXPORT).ok_or(Failure::State)?)?;
    for import in Import::ALL {
        let (params, results) = import.arity();
        let ty = FuncType::new(vec![ValType::I32; usize::from(params)], vec![ValType::I32; usize::from(results)]);
        linker.func_new("env", import.name(), ty, move |_: Caller<'_, ()>, params: &[Val], results: &mut [Val]| match import {
            Import::Load => suspend(true, params),
            Import::Store => suspend(false, params),
            Import::Add
            | Import::Sub
            | Import::Logic
            | Import::Inc
            | Import::Dec
            | Import::Neg
            | Import::Shift
            | Import::DoubleShift
            | Import::MulDiv
            | Import::ImulTruncating
            | Import::BitScan
            | Import::BitTest
            | Import::Cond
            | Import::Popped
            | Import::Pushed => arith(import, params, results),
        })?;
    }
Ok(Parts { engine, linker, memory, links, shared: Shared { store, guest } })
}

impl Wasmi {
    /// 空の実行器。
    ///
    /// # Errors
    ///
    /// wasmi が記憶や import を作れない。
    pub fn new() -> Result<Wasmi, Failure> {
        let Parts { engine, linker, memory, links, shared } = build(&[])?;
        Ok(Wasmi { engine, linker, shared: Rc::new(RefCell::new(shared)), memory, links, linked: Vec::new(), broken: false, live: 0, held: 0 })
    }


    /// Store を作り直す (読み込んだ module を全て解放する)。ゲストのメモリの領域の内容は写して残し、
    /// 領域 ([`Engine::region`]) は新しい Store を見る。
    fn rebuild(&mut self) -> Result<(), Failure> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let bytes = shared.guest.data(&shared.store).to_vec();
        let Parts { engine, linker, memory, links, shared: fresh } = build(&bytes)?;
        *shared = fresh;
        drop(shared);
        (self.engine, self.linker, self.memory, self.links) = (engine, linker, memory, links);
        (self.linked, self.broken, self.live, self.held) = (Vec::new(), false, 0, 0);
        Ok(())
    }

    /// 状態の記憶の `at` から `out` の長さだけ読む。
    fn state_read(&self, at: u32, out: &mut [u8]) -> Result<(), Failure> {
        let shared = self.shared.try_borrow().map_err(|_| Failure::State)?;
        let at = usize::try_from(at).map_err(|_| Failure::State)?;
        self.memory.read(&shared.store, at, out).map_err(|_| Failure::State)
    }

    /// 状態の記憶の `at` から `data` を書く。
    fn state_write(&self, at: u32, data: &[u8]) -> Result<(), Failure> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let at = usize::try_from(at).map_err(|_| Failure::State)?;
        self.memory.write(&mut shared.store, at, data).map_err(|_| Failure::State)
    }

    /// 状態の記憶の `at` からの 4 バイト。
    fn word(&self, at: u32) -> Result<u32, Failure> {
        let mut bytes = [0; 4];
        self.state_read(at, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 速い経路の表の写しを `env.guest` の先頭へ書く。ブロックは呼び出しの間これを引く。表が無い、
    /// 項目の数が違う、または表の領域がこの実行器の領域でなければ、何も載っていない表
    /// ([`abi::NEVER_TABLE`]) にする (全てのアクセスが遅い経路を通る)。
    fn copy_table<B: Backing>(&self, bus: &B) -> Result<(), Failure> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let Shared { store, guest } = &mut *shared;
        let out = guest.data_mut(store).get_mut(..TABLE_BYTES).ok_or(Failure::State)?;
        let ours = bus.fast().filter(|fast| fast.table.slots() == abi::TLB_SLOTS && u64::from(fast.region) == REGION_AT);
        if !ours.is_some_and(|fast| fast.table.copy_to(out)) {
            for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(abi::NEVER_TABLE) {
                *chunk = word.to_le_bytes();
            }
        }
        Ok(())
    }

    /// 受け渡しの領域の長さ `len` の範囲 (領域の外へ出るなら失敗)。
    fn scratch_len(len: u32) -> Result<usize, Failure> {
        let len = usize::try_from(len).map_err(|_| Failure::State)?;
        if len > usize::try_from(abi::SCRATCH_BYTES).map_err(|_| Failure::State)? {
            return Err(Failure::State);
        }
        Ok(len)
    }

    /// 中断したアクセスにゲストのメモリで答え、`store` の結果を返す。書き込みは、状態の記憶の
    /// [`RUNNING`] が指すブロック (入口のブロック `code` か、`chain` につないだブロック) に照らす。
    /// 見張った頁を書いたら、その場でつなぎを全て外して `unlinked` を立てる。
    fn answer<B: Backing>(&mut self, access: Access, bus: &mut B, code: Running, chain: &Chain, out: &mut Out) -> Result<i32, Failure> {
        let mut buffer = vec![0; Wasmi::scratch_len(access.len)?];
        let word = matches!(access.len, 1 | 2 | 4);
        if access.load {
            let read = bus.load(access.addr, &mut buffer);
            match read {
                Ok(()) => self.state_write(SCRATCH, &buffer)?,
                Err(error) => out.fault = Some(error),
            }
            if word && read.is_ok() {
                self.missed(bus, access.addr, false)?;
            }
            return Ok(i32::from(read.is_err()));
        }
        let running = self.word(RUNNING)?;
        let running = if running == code.span.start { code } else { chain.running(running).ok_or(Failure::State)? };
        self.state_read(SCRATCH, &mut buffer)?;
        let watched = bus.watched_writes();
        let written = bus.store(access.addr, &buffer);
        if bus.watched_writes() != watched {
            self.clear()?;
            out.unlinked = true;
        }
        match written {
            Ok(()) if word => self.missed(bus, access.addr, true)?,
            Ok(()) => {}
            Err(error) => out.fault = Some(error),
        }
        Ok(Stored::of(&written, access.addr, access.len, running, bus).number())
    }

    /// 速い経路で外れて遅い経路で答えた 1・2・4 バイトのアクセスの頁を表に載せ、写しを書き直す。
    fn missed<B: Backing>(&self, bus: &mut B, addr: u32, write: bool) -> Result<(), Failure> {
        bus.missed(addr, write);
        self.copy_table(bus)
    }

    /// つなぎの表の置いた欄を全て空にする。
    fn clear(&mut self) -> Result<(), Failure> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        for slot in core::mem::take(&mut self.linked) {
            self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Null)).map_err(|error| Failure::Wasmi(Error::from(error)))?;
        }
        Ok(())
    }
}

/// 一度の呼び出しの間に答えから分かったこと。
#[derive(Default)]
struct Out {
    fault: Option<MemFault>,
    unlinked: bool,
}

impl<B: Backing> Engine<B> for Wasmi {
    type Module = Instance;
    type Error = Failure;

    fn instantiate(&mut self, wasm: &[u8]) -> Result<Instance, Failure> {
        wasmparser::Validator::new().validate_all(wasm).map_err(|error| Failure::Invalid(error.to_string()))?;
        let module = Module::new(&self.engine, wasm)?;
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let instance = self.linker.instantiate_and_start(&mut shared.store, &module)?;
        self.live = self.live.saturating_add(1);
        self.held = self.held.saturating_add(wasm.len());
        Ok(instance)
    }

    fn release(&mut self, _module: Instance) {
        self.live = self.live.saturating_sub(1);
        if self.live == 0 && self.held > 0 {
            // 作り直せなければ、持ったまま次に返されるのを待つ (held はそのまま数える)。作り直しの途中で
            // 失敗しても、Store は前のまま (置き換えは最後に一度だけ行う)。
            self.rebuild().ok();
        }
    }

    fn held(&self) -> usize {
        self.held
    }

    fn region(&mut self) -> Box<dyn Region> {
        Box::new(WasmiRegion { shared: Rc::clone(&self.shared) })
    }

    fn link(&mut self, start: u32, module: &Instance) -> Result<(), Failure> {
        let slot = abi::link_slot(start);
        self.state_write(LINK_TAGS.saturating_add(slot.saturating_mul(4)), &start.to_le_bytes())?;
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let run = module.get_func(&shared.store, "run").ok_or(Failure::State)?;
        self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Val(run))).map_err(|error| Failure::Wasmi(Error::from(error)))?;
        drop(shared);
        self.linked.push(slot);
        Ok(())
    }

    fn unlink(&mut self) {
        // 空にできなかったら (欄の番号か関数の型が表に合わない)、以後の呼び出しは全て失敗にする
        // (つないだままのブロックへ移らせない)。
        if self.clear().is_err() {
            self.broken = true;
        }
    }

    fn call(&mut self, module: &Instance, cpu: &mut Cpu, bus: &mut B, budget: u64, code: Running, chain: &Chain) -> Result<Called, Failure> {
        if self.broken {
            return Err(Failure::Unlink);
        }
        let bases = abi::Bases { tlb: 0, region: u32::try_from(REGION_AT).map_err(|_| Failure::State)? };
        self.state_write(0, &abi::encode(cpu, bases))?;
        self.copy_table(bus)?;
        let mut out = Out::default();
        let mut call = {
            let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
            let run = module.get_typed_func::<i64, i32>(&shared.store, "run")?;
            run.call_resumable(&mut shared.store, i64::try_from(budget).unwrap_or(i64::MAX))?
        };
        let number = loop {
            match call {
                TypedResumableCall::Finished(number) => break number,
                TypedResumableCall::HostTrap(trap) => {
                    let access = *trap.host_error().downcast_ref::<Access>().ok_or(Failure::State)?;
                    // 答えるときは Store を借りていない (ゲストのメモリの領域も同じ Store の中にある)。
                    let status = self.answer(access, bus, code, chain, &mut out)?;
                    let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
                    call = trap.resume(&mut shared.store, &[Val::I32(status)])?;
                }
                TypedResumableCall::OutOfFuel(_) => return Err(Failure::State),
            }
        };
        let mut state = [0; STATE_LEN];
        self.state_read(0, &mut state)?;
        let returned = abi::decode(&state, cpu).ok_or(Failure::State)?;
        Ok(Called { code: number, steps: returned.steps, trap: returned.trap, fault: out.fault, unlinked: out.unlinked })
    }
}
