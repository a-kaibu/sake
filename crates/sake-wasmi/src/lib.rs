//! sake-wasmi: 翻訳したブロック ([`sake_wasm`]) を Wasm の解釈器 wasmi で動かす実行器
//! ([`sake_wasm::dispatch::Engine`] の実装)。
//!
//! メモリの import (`load`・`store`) は、呼び出しを中断して返り ([`wasmi`] の再開できる
//! 呼び出し)、ここでゲストのメモリ (`Bus`) で答えてから再開する。ゲストのメモリを wasmi の
//! 記憶に預けないので、どんな寿命の `Bus` でも動かせる。演算の import は
//! [`sake_wasm::helpers::call`] がその場で答える (型の決まった関数で、呼び出しごとに確保しない)。読み込む module は
//! wasmi が検証する。
//! 速い経路の表は、呼び出しの初めと、表に載せた後ごとに `env.guest` の先頭へ写す (表を変えるのは
//! ホストだけなので、写しはいつも同じ内容)。ゲストのメモリの領域は `env.guest` の [`REGION_AT`] から。
//! つなぎの表は Store の中の funcref の表で、それを import するのはつなぎの module
//! ([`sake_wasm::chain`]) だけである。ブロックはその `env.chain` を末尾呼び出しし、`chain` が
//! 末尾呼び出し (`return_call_indirect`、wasmi では既定で使える) で表の中のブロックへ移る。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

use core::cell::RefCell;
use core::fmt;
use std::rc::Rc;

use sake_cpu::Cpu;
use sake_cpu::exec::MemFault;
use sake_wasm::float;
use sake_wasm::abi::{self, Import, LINK_SLOTS, LINK_TAGS, RUNNING, Running, SCRATCH, Stored};
use sake_wasm::batch::{Batch, export_name};
use sake_wasm::dispatch::{Called, Chain, Engine};
use sake_guestmem::backing::{Backing, Fast, Filled};
use sake_wasm::helpers::{self, BadCall};
use sake_guestmem::region::{BlockRegion, Region, RegionFull, RegionSource};
/// 読み込んだブロック: module の `run` (呼び出しのたびに名前で引かない)。
#[derive(Clone, Copy, Debug)]
pub struct Block(TypedFunc<i64, i32>);
use wasmi::{Caller, Error, Linker, Memory, MemoryType, Module, Nullable, Ref, RefType, Store, Table, TableType, TypedFunc, TypedResumableCall, Val};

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

/// helpers が受け付けなかった演算の呼び出し (wasmi の誤りに包んで止める)。
#[derive(Debug)]
struct Refused(helpers::BadCall);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

impl core::error::Error for Refused {}

impl wasmi::errors::HostError for Refused {}

/// 実行器の失敗。
#[derive(Debug)]
pub enum Failure {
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
    /// `env.guest` の先頭に今ある速い経路の表の写し。同じなら写し直さない。
    copied: Copied,
}

/// `env.guest` の先頭にある速い経路の表の写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Copied {
    /// まだ写していない (作り直した直後)。
    Nothing,
    /// 何も載っていない表 ([`abi::NEVER_TABLE`])。
    Never,
    /// メモリ `space` の、項目の番地 `addr` の表の、変更の番号 `epoch` の内容。
    Table { space: sake_guestmem::backing::Space, addr: usize, epoch: u64 },
}

/// `bus` の速い経路の表 (写せるものだけ) と、その全てを写した後の覚え。
///
/// # 契約
/// - 後: `bus` の表が項目の数と領域の先頭の合うものならそれと、その今の内容の覚え。違えば `None` と、何も載っていない表の覚え
fn shown<B: Backing>(bus: &B) -> (Option<Fast<'_>>, Copied) {
    let ours = bus.fast().filter(|fast| fast.table.slots() == sake_guestmem::tlb::TLB_SLOTS && u64::from(fast.region) == REGION_AT);
    let copied = ours.map_or(Copied::Never, |fast| Copied::Table { space: bus.space(), addr: fast.table.host_addr(), epoch: fast.table.epoch() });
    (ours, copied)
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
const TABLE_BYTES: usize = sake_guestmem::tlb::TLB_WORDS * 4;
const _: () = assert!(TABLE_BYTES <= 1 << 16, "表の写しは領域の前に収める (REGION_AT)");
/// 表の一項目のバイト数。
const ENTRY_BYTES: usize = 12;
const _: () = assert!(sake_guestmem::tlb::TLB_ENTRY_BYTES == 12, "ENTRY_BYTES は表の一項目と同じ長さ");
/// 受け渡しの領域のバイト数 ([`abi::SCRATCH_BYTES`])。メモリの import の一度のアクセスはこれを超えない。
const SCRATCH_LEN: usize = 32;
const _: () = assert!(abi::SCRATCH_BYTES == 32, "SCRATCH_LEN は受け渡しの領域と同じ長さ");

/// wasmi の実行器の Store の中の領域 ([`Region`])。
pub struct WasmiRegion {
    shared: Rc<RefCell<Shared>>,
}

impl WasmiRegion {
    /// 領域の `at` から `len` バイトの、`env.guest` の中の範囲。
    ///
    /// # 契約
    /// - 拒む: `REGION_AT + at` から `len` バイトが `env.guest` の外へ出る (番地があふれるのも含む) なら `None`
    /// - 後: `env.guest` の中の `REGION_AT + at` から `len` バイトの範囲
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (外へ出れば拒む)
    #[flux_rs::spec(fn(&Shared, u64, usize) -> Option<core::ops::Range<usize>>)]
    fn span(shared: &Shared, at: u64, len: usize) -> Option<core::ops::Range<usize>> {
        let start = usize::try_from(REGION_AT.checked_add(at)?).ok()?;
        let end = start.checked_add(len)?;
        (end <= shared.guest.data(&shared.store).len()).then_some(start..end)
    }
}

impl Region for WasmiRegion {
    ///
    /// 篩型で絞らない: 長さはどの値でも (伸ばせなければ拒む)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), RegionFull>)]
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

    ///
    /// 篩型で絞らない: 番地はどの値でも、切れ端はどの長さでも (外へ出れば偽)
    #[flux_rs::spec(fn(&Self, u64, &mut [u8]) -> bool)]
    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        let Ok(shared) = self.shared.try_borrow() else { return false };
        let Some(range) = Self::span(&shared, at, out.len()) else { return false };
        shared.guest.data(&shared.store).get(range).is_some_and(|bytes| {
            out.copy_from_slice(bytes);
            true
        })
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも、切れ端はどの長さでも (外へ出れば偽)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> bool)]
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let Ok(mut shared) = self.shared.try_borrow_mut() else { return false };
        let Some(range) = Self::span(&shared, at, data.len()) else { return false };
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(store).get_mut(range).is_some_and(|bytes| {
            bytes.copy_from_slice(data);
            true
        })
    }

    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (外へ出れば偽)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> bool)]
    fn zero(&mut self, at: u64, len: u64) -> bool {
        let Ok(mut shared) = self.shared.try_borrow_mut() else { return false };
        let Some(range) = usize::try_from(len).ok().and_then(|len| Self::span(&shared, at, len)) else { return false };
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(store).get_mut(range).is_some_and(|bytes| {
            bytes.fill(0);
            true
        })
    }
}

impl BlockRegion for WasmiRegion {
    ///
    /// 篩型で絞らない: 定数を返すだけ (REGION_AT はどの値でもよい)
    #[flux_rs::spec(fn(&Self) -> u32)]
    fn base(&self) -> u32 {
        u32::try_from(REGION_AT).unwrap_or(0)
    }
}

/// 演算の import `import` を引数 `args` で答える (呼び出しごとに確保しない固定の長さの配列で)。
///
/// # 契約
/// - 拒む: helpers が受け付けなければ (メモリの import、引数か結果の数が型と違う、知らない番号) wasmi の誤り
/// - 後: helpers::call と同じ答え
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (数が違えば helpers が拒む)
#[flux_rs::spec(fn(Import, [i32; P]) -> Result<[i32; R], Error>)]
fn answer<const P: usize, const R: usize>(import: Import, args: [i32; P]) -> Result<[i32; R], Error> {
    let mut out = [0i32; R];
    helpers::call(import, &args, &mut out).map_err(|bad| Error::host(Refused(bad)))?;
    Ok(out)
}

/// # 契約
/// - 拒む: 長さが負なら wasmi の誤り
/// - 後: 常に `Err`。長さが負でなければ中断の誤り (`Access`: 読みか書きか、番地、長さ) で呼び出しを止める
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と長さはどの値でも (中断の誤りに載せるだけ)
#[flux_rs::spec(fn(bool, i32, i32) -> Result<i32, Error>)]
fn suspend(load: bool, addr: i32, len: i32) -> Result<i32, Error> {
    let len = u32::try_from(len).map_err(|_| Error::new("負の長さ"))?;
    Err(Error::host(Access { load, addr: addr.cast_unsigned(), len }))
}

/// `import` を、型の決まった (引数と結果を wasmi の値の列に詰め替えず、呼び出しごとに確保しない) 関数として
/// `linker` に定義する。引数と結果の数は [`Import::arity`] と同じ (違えばブロックの読み込みが型の違いで失敗する)。
///
/// # 契約
/// - 拒む: wasmi が定義できなければ (同じ名前が二度) その誤り
/// - 後: `env` の `import` の名前に、メモリの import なら中断し、演算の import なら helpers で答える関数を定義した
/// - 変える: linker
/// - 失敗: 変えうる linker — wasmi が同じ名前を拒めば、その関数は足さない (他の import は前のまま)
fn define(linker: &mut Linker<()>, import: Import) -> Result<(), wasmi::errors::LinkerError> {
    let name = import.name();
    match import {
        Import::Load => linker.func_wrap("env", name, |_: Caller<'_, ()>, addr: i32, len: i32| suspend(true, addr, len)),
        Import::Store => linker.func_wrap("env", name, |_: Caller<'_, ()>, addr: i32, len: i32| suspend(false, addr, len)),
        Import::Cond | Import::Popped => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32| answer(import, [a, b]).map(|[r]| r)),
        Import::Pushed => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32| answer(import, [a]).map(|[r]| r)),
        Import::Add | Import::Sub => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32, d: i32| answer(import, [a, b, c, d]).map(|[x, y, z]| (x, y, z))),
        Import::Logic | Import::Inc | Import::Dec | Import::Neg => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32| answer(import, [a, b]).map(|[x, y, z]| (x, y, z))),
        Import::Shift | Import::DoubleShift => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32, d: i32, e: i32| answer(import, [a, b, c, d, e]).map(|[x, y, z]| (x, y, z))),
        Import::MulDiv => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32, d: i32, e: i32| answer(import, [a, b, c, d, e]).map(|[v, w, x, y, z]| (v, w, x, y, z))),
        Import::ImulTruncating => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32| answer(import, [a, b, c]).map(|[x, y, z]| (x, y, z))),
        Import::BitScan => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32, b: i32, c: i32| answer(import, [a, b, c]).map(|[w, x, y, z]| (w, x, y, z))),
        Import::BitTest => linker.func_wrap("env", name, move |_: Caller<'_, ()>, a: i32| answer(import, [a]).map(|[x, y]| (x, y))),
    }?;
    Ok(())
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
///
/// # 契約
/// - 拒む: wasmi が記憶・表・つなぎの module・import を作れない、または `guest_bytes` の頁の数が u32 に収まらなければ失敗
/// - 後: 新しい Store、内容が `guest_bytes` の `env.guest` (少なくとも `REGION_AT` バイト)、空のつなぎの表、全ての import を定義した linker
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (記憶の初めの内容)
#[flux_rs::spec(fn(&[u8]) -> Result<Parts, Failure>)]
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
    chaining.define("env", "guest", guest)?;
    chaining.define("env", "links", links)?;
    // 呼び口 (`call`) の表。wasmi は Rust からブロックを直に呼ぶので、欄を置かない。
    chaining.define("env", "blocks", Table::new(&mut store, TableType::new(RefType::Func, 0, None), Ref::Func(Nullable::Null))?)?;
    let chain = chaining.instantiate_and_start(&mut store, &Module::new(&engine, sake_wasm::chain::module())?)?;
    linker.define("env", sake_wasm::chain::EXPORT, chain.get_func(&store, sake_wasm::chain::EXPORT).ok_or(Failure::State)?)?;
    linker.define("env", sake_wasm::chain::FLAGS_EXPORT, chain.get_func(&store, sake_wasm::chain::FLAGS_EXPORT).ok_or(Failure::State)?)?;
    for import in Import::ALL {
        define(&mut linker, import)?;
    }
    linker.func_wrap("env", float::EXPORT, |op: i32, control: i32, a: i64, a_exponent: i32, b: i64, b_exponent: i32| {
        let float::Answer { value, meta } = float::answer([op, control], [(a, a_exponent), (b, b_exponent)]);
        (value.cast_signed(), meta.cast_signed())
    })?;
Ok(Parts { engine, linker, memory, links, shared: Shared { store, guest } })
}

impl Wasmi {
    /// 空の実行器。
    ///
    /// # Errors
    ///
    /// wasmi が記憶や import を作れない。
    ///
    /// # 契約
    /// - 拒む: wasmi が記憶や import を作れなければ失敗
    /// - 後: 何も読み込んでいない、つないでいない実行器 @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 失敗: 何も変えない @test(baseline_blocks_with_the_fast_path_run_the_same)
    pub fn new() -> Result<Wasmi, Failure> {
        let Parts { engine, linker, memory, links, shared } = build(&[])?;
        Ok(Wasmi { engine, linker, shared: Rc::new(RefCell::new(shared)), memory, links, linked: Vec::new(), broken: false, live: 0, held: 0, copied: Copied::Nothing })
    }


    /// Store を作り直す (読み込んだ module を全て解放する)。ゲストのメモリの領域の内容は写して残し、
    /// 領域 ([`Engine::region`]) は新しい Store を見る。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または新しい Store を作れなければ失敗
    /// - 後: 新しい Store の上に作り直し、ゲストのメモリの領域の内容を写して残す。読み込んだ数・持つバイト数・つなぎは 0。間に並ぶのは前と新しいゲストのメモリだけ @test(sake-wasmi::rebuild a_rebuild_holds_the_old_and_the_new_guest_memory_and_nothing_more)
    /// - 変える: self.engine, self.linker, self.memory, self.links, self.linked, self.broken, self.live, self.held, self.copied, self.shared
    /// - 失敗: 何も変えない
    fn rebuild(&mut self) -> Result<(), Failure> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        // 前の Store のゲストのメモリから直に写す (別の Vec へ一度写すと、作り直しの間にゲストのメモリが三つ並ぶ)。
        let Parts { engine, linker, memory, links, shared: fresh } = build(shared.guest.data(&shared.store))?;
        *shared = fresh;
        drop(shared);
        (self.engine, self.linker, self.memory, self.links) = (engine, linker, memory, links);
        (self.linked, self.broken, self.live, self.held, self.copied) = (Vec::new(), false, 0, 0, Copied::Nothing);
        Ok(())
    }

    /// 状態の記憶の `at` から `out` の長さだけ読む。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または状態の記憶の外へ出るなら失敗
    /// - 後: `out` に状態の記憶の `at` からの `out` の長さを読む
    /// - 変える: out
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも、切れ端はどの長さでも (外へ出れば拒む)
    #[flux_rs::spec(fn(&Self, u32, &mut [u8]) -> Result<(), Failure>)]
    fn state_read(&self, at: u32, out: &mut [u8]) -> Result<(), Failure> {
        let shared = self.shared.try_borrow().map_err(|_| Failure::State)?;
        let at = usize::try_from(at).map_err(|_| Failure::State)?;
        let end = at.checked_add(out.len()).ok_or(Failure::State)?;
        // 範囲を先に確かめ、失敗では `out` に書かない。
        let bytes = self.memory.data(&shared.store).get(at..end).ok_or(Failure::State)?;
        out.copy_from_slice(bytes);
        Ok(())
    }

    /// 状態の記憶の SIMD の部分へ `cpu` の MXCSR と XMM を書く (SSE を使わない呼び出しの経路を小さく保つため、別の関数にする)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられなければ Failure::State
    /// - 後: 状態の記憶の MXCSR から abi::encode_simd(cpu) を書く @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.shared
    /// - 失敗: 変えうる self.shared — 借りるだけで、範囲が無ければ書く前に失敗する (state_write と同じ)
    #[inline(never)]
    fn write_simd(&self, cpu: &Cpu) -> Result<(), Failure> {
        self.state_write(abi::MXCSR, &abi::encode_simd(cpu))
    }

    /// 状態の記憶の SIMD の部分から `cpu` の XMM を戻す (SSE を使わない呼び出しの経路を小さく保つため、別の関数にする)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられなければ Failure::State (`cpu` は変えない)
    /// - 後: abi::decode_simd で状態の記憶の XMM を `cpu` へ戻す @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: cpu
    /// - 失敗: 変えうる cpu — 読めなければ cpu へ書く前に失敗する (decode_simd は長さを先に確かめる)
    #[inline(never)]
    fn read_simd(&self, cpu: &mut Cpu) -> Result<(), Failure> {
        let mut simd = [0; abi::SIMD_LEN];
        self.state_read(abi::MXCSR, &mut simd)?;
        abi::decode_simd(&simd, cpu).ok_or(Failure::State)
    }

    /// `cpu` の x87 の状態を状態の記憶の x87 の部分へ書く (x87 を使わない呼び出しの経路を小さく保つため、別の関数にする)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられなければ Failure::State
    /// - 後: abi::encode_x87 の内容を状態の記憶の abi::X87 から書く @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self.shared
    /// - 失敗: 変えうる self.shared — 借りるだけで、範囲が無ければ書く前に失敗する (state_write と同じ)
    #[inline(never)]
    fn write_x87(&self, cpu: &Cpu) -> Result<(), Failure> {
        self.state_write(abi::X87, &abi::encode_x87(cpu))
    }

    /// 状態の記憶の x87 の部分から `cpu` の x87 の状態を戻す (遅延した C1 は作る)。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が借りられないか、遅延した C1 の番号を知らなければ Failure::State (`cpu` は変えない)
    /// - 後: abi::decode_x87 で状態の記憶の x87 の状態を `cpu` へ戻す @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: cpu
    /// - 失敗: 変えうる cpu — decode_x87 は書く前に全てを確かめる
    #[inline(never)]
    fn read_x87(&self, cpu: &mut Cpu) -> Result<(), Failure> {
        let mut x87 = [0; abi::X87_LEN];
        self.state_read(abi::X87, &mut x87)?;
        abi::decode_x87(&x87, cpu).ok_or(Failure::State)
    }

    /// 状態の記憶の `at` から `data` を書く。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または状態の記憶の外へ出るなら失敗
    /// - 後: 状態の記憶の `at` から `data` を書く
    /// - 変える: self.shared
    /// - 失敗: 変えうる self.shared — 借りるだけで、範囲が無ければ書く前に失敗する (wasmi の `data_mut` は貸すだけ)
    ///
    /// 篩型で絞らない: 番地はどの値でも、切れ端はどの長さでも (外へ出れば拒む)
    #[flux_rs::spec(fn(&Self, u32, &[u8]) -> Result<(), Failure>)]
    fn state_write(&self, at: u32, data: &[u8]) -> Result<(), Failure> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let at = usize::try_from(at).map_err(|_| Failure::State)?;
        let end = at.checked_add(data.len()).ok_or(Failure::State)?;
        // 範囲を先に確かめ、失敗では何も書かない。
        let Some(bytes) = self.memory.data_mut(&mut shared.store).get_mut(at..end) else { return Err(Failure::State) };
        bytes.copy_from_slice(data);
        Ok(())
    }

    /// 状態の記憶の `at` からの 4 バイト。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶の `at` から 4 バイトを読めなければ失敗
    /// - 後: 状態の記憶の `at` からの 4 バイト (リトルエンディアン)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (外へ出れば拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Result<u32, Failure>)]
    fn word(&self, at: u32) -> Result<u32, Failure> {
        let mut bytes = [0; 4];
        self.state_read(at, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 速い経路の表の写しを `env.guest` の先頭へ書く。ブロックは呼び出しの間これを引く。表が無い、
    /// 項目の数が違う、または表の領域がこの実行器の領域でなければ、何も載っていない表
    /// ([`abi::NEVER_TABLE`]) にする (全てのアクセスが遅い経路を通る)。前に写した表と同じメモリ・同じ番地・
    /// 同じ変更の番号 ([`sake_guestmem::backing::FastTable::epoch`]) なら、写しは今も同じなので写し直さない
    /// (ブロックの呼び出しごとに表の全体を写さない)。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または `env.guest` が表の写しより短ければ失敗
    /// - 後: `env.guest` の先頭に `bus` の速い経路の表の写しがある。使えない表なら何も載っていない表。写したものを self.copied に覚える @test(sake-wasm::differential fast::a_loop_over_data_takes_the_fast_path)
    /// - 変える: self.copied, self.shared
    /// - 失敗: 変えうる self.copied, self.shared — 借りるだけで、表の写しの範囲が無ければ書く前に失敗する (wasmi の `data_mut` は貸すだけ)。覚えは写す前に消す
    fn copy_table<B: Backing>(&mut self, bus: &B) -> Result<(), Failure> {
        let (ours, wanted) = shown(bus);
        if wanted == self.copied {
            return Ok(());
        }
        self.copied = Copied::Nothing;
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let Shared { store, guest } = &mut *shared;
        let out = guest.data_mut(&mut *store).get_mut(..TABLE_BYTES).ok_or(Failure::State)?;
        if ours.is_some_and(|fast| fast.table.copy_to(out)) {
            self.copied = wanted;
        } else {
            for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(&abi::NEVER_TABLE) {
                *chunk = word.to_le_bytes();
            }
            self.copied = Copied::Never;
        }
        Ok(())
    }

    /// 受け渡しの領域の長さ `len` の範囲 (領域の外へ出るなら失敗)。
    ///
    /// # 契約
    /// - 拒む: `len` が受け渡しの領域より長ければ失敗
    /// - 後: `len` (usize)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 長さはどの値でも (受け渡しの領域より長ければ拒む)
    #[flux_rs::spec(fn(u32) -> Result<usize, Failure>)]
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
    ///
    /// # 契約
    /// - 前: 呼び出しが中断したところで、Store を借りていない @caller
    /// - 拒む: 受け渡しの領域を越える長さ、状態の記憶を読み書きできない、走っているブロックが分からない、表を写せない、またはつなぎを外せなければ失敗
    /// - 後: 読みなら `bus` から読んだ値を受け渡しの領域に置き、失敗の有無 (0 か 1) を返す。書きなら受け渡しの領域の値を `bus` へ書き、`Stored` の番号を返す。見張った頁を書けばつなぎを全て外して `out.unlinked` を立てる。アクセスの失敗は `out.fault` に入れる
    /// - 変える: bus, out.fault, out.unlinked, self.copied, self.linked, self.links, self.shared
    /// - 失敗: 変えうる bus, out.fault, out.unlinked, self.copied, self.linked, self.links, self.shared — `bus` へ書いた後に状態の記憶や表で失敗しうる。呼び出しは止まり、上は実行器ごと誤りとして扱う
    /// - 順序: `bus` への書き込みは、見張った書き込みの数を比べる前に一度だけ
    ///
    /// 篩型で絞らない: 整数はどの値でも (中断を答えるだけ)
    #[flux_rs::spec(fn<B>(&mut Self, Access, &mut B, Running, &Chain, &mut Out) -> Result<i32, Failure>)]
    fn answer<B: Backing>(&mut self, access: Access, bus: &mut B, code: Running, chain: &Chain, out: &mut Out) -> Result<i32, Failure> {
        // 受け渡しの領域より長いアクセスは無いので、呼び出しごとに確保せず固定の長さの配列を使う。
        let mut storage = [0u8; SCRATCH_LEN];
        let buffer = storage.get_mut(..Wasmi::scratch_len(access.len)?).ok_or(Failure::State)?;
        let fills = usize::try_from(access.len).is_ok_and(sake_wasm::abi::fills);
        if access.load {
            let read = bus.load(access.addr, buffer);
            match read {
                Ok(()) => self.state_write(SCRATCH, buffer)?,
                Err(error) => out.fault = Some(error),
            }
            if fills && read.is_ok() {
                self.missed(bus, access.addr, false)?;
            }
            return Ok(i32::from(read.is_err()));
        }
        let running = self.word(RUNNING)?;
        let running = if running == code.span.start { code } else { chain.running(running).ok_or(Failure::State)? };
        self.state_read(SCRATCH, buffer)?;
        let watched = bus.watch_epoch();
        let written = bus.store(access.addr, buffer);
        if bus.watch_epoch() != watched {
            self.clear()?;
            out.unlinked = true;
        }
        match written {
            Ok(()) if fills => self.missed(bus, access.addr, true)?,
            Ok(()) => {}
            Err(error) => out.fault = Some(error),
        }
        Ok(Stored::of(&written, access.addr, access.len, running, bus).number())
    }

    /// 速い経路で外れて遅い経路で答えたアクセス ([`sake_wasm::abi::fills`]) の頁を表に載せ、写しを書き直す。
    ///
    /// # 契約
    /// - 拒む: 表の写しを書けなければ失敗
    /// - 後: `addr` の頁を `bus` の速い経路の表に載せ、写しを表と同じにする。写しが載せる前の表と同じで、一つの項目しか変わっていなければ、その項目だけを写す @test(sake-wasm::differential fast::optimized_blocks_with_the_fast_path_run_the_same)
    /// - 変える: bus, self.copied, self.shared
    /// - 失敗: 変えうる bus, self.copied — 表に載せた後に写しを書けないことがある。表は正しく、写しが古いだけ (覚えは消えているので、次に写し直す)
    /// - 順序: 表に載せてから写す
    ///
    /// 篩型で絞らない: 番地はどの値でも (表へ載せるだけ)
    #[flux_rs::spec(fn<B>(&mut Self, &mut B, u32, bool) -> Result<(), Failure>)]
    fn missed<B: Backing>(&mut self, bus: &mut B, addr: u32, write: bool) -> Result<(), Failure> {
        let current = shown(bus).1 == self.copied;
        let Filled::Only(slot) = bus.missed(addr, write) else { return self.copy_table(bus) };
        let (Some(fast), wanted) = shown(bus) else { return self.copy_table(bus) };
        let mut entry = [0; ENTRY_BYTES];
        if !current || !fast.table.copy_entry(slot, &mut entry) {
            return self.copy_table(bus);
        }
        let at = usize::try_from(slot).ok().and_then(|slot| slot.checked_mul(ENTRY_BYTES)).ok_or(Failure::State)?;
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(&mut *store).get_mut(at..).and_then(<[u8]>::first_chunk_mut).map(|out| *out = entry).ok_or(Failure::State)?;
        self.copied = wanted;
        Ok(())
    }

    /// つなぎの表の置いた欄を全て空にする。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、またはつなぎの表の欄を空にできなければ失敗
    /// - 後: つなぎの表の置いた欄を全て空にし、置いた欄の並びを空にする
    /// - 変える: self.linked, self.links, self.shared
    /// - 失敗: 変えうる self.linked, self.links — 並びは先に空にするので、空にしきれなかった欄が表に残りうる。上は以後の呼び出しを全て失敗にする (`broken`)
    fn clear(&mut self) -> Result<(), Failure> {
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        for slot in self.linked.drain(..) {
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

impl RegionSource for Wasmi {
    type Region = WasmiRegion;

    fn region(&mut self) -> WasmiRegion {
        WasmiRegion { shared: Rc::clone(&self.shared) }
    }
}

impl Engine for Wasmi {
    type Module = Block;
    type Error = Failure;

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (module のバイト列)
    #[flux_rs::spec(fn(&mut Self, &Batch) -> Result<Vec<Block>, Failure>)]
    fn instantiate(&mut self, batch: &Batch) -> Result<Vec<Block>, Failure> {
        // wasmi の Module::new が検証する (前に別の検証器で検証し直さない)。
        let module = Module::new(&self.engine, batch.bytes())?;
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        let instance = self.linker.instantiate_and_start(&mut shared.store, &module)?;
        let runs = (0..batch.count()).map(|index| instance.get_typed_func::<i64, i32>(&shared.store, &export_name(index)).map(Block)).collect::<Result<Vec<Block>, _>>()?;
        self.live = self.live.saturating_add(runs.len());
        self.held = self.held.saturating_add(batch.bytes().len());
        Ok(runs)
    }

    fn release(&mut self, _module: Block) {
        self.live = self.live.saturating_sub(1);
        if self.live == 0 && self.held > 0 {
            // 作り直せなければ、持ったまま次に返されるのを待つ (held はそのまま数える)。作り直しの途中で
            // 失敗しても、Store は前のまま (置き換えは最後に一度だけ行う)。
            self.rebuild().ok();
        }
    }

    ///
    /// 篩型で絞らない: 個数はどの値でも (表の数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn held(&self) -> usize {
        self.held
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも (表へ載せるだけ)
    #[flux_rs::spec(fn(&mut Self, abi::Slot, u32, &Block) -> Result<(), Failure>)]
    fn link(&mut self, slot: abi::Slot, start: u32, module: &Block) -> Result<(), Failure> {
        let slot = slot.index();
        self.state_write(LINK_TAGS.saturating_add(slot.saturating_mul(4)), &start.to_le_bytes())?;
        let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
        self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Val(*module.0.func()))).map_err(|error| Failure::Wasmi(Error::from(error)))?;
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

    fn call<B: Backing>(&mut self, module: &Block, cpu: &mut Cpu, bus: &mut B, run: abi::Run, code: Running, chain: &Chain) -> Result<Called, Failure> {
        if self.broken {
            return Err(Failure::Unlink);
        }
        let bases = abi::Bases { tlb: 0, region: u32::try_from(REGION_AT).map_err(|_| Failure::State)? };
        self.state_write(0, &abi::encode(cpu, bases))?;
        if run.sync.simd {
            self.write_simd(cpu)?;
        }
        if run.sync.x87 {
            self.write_x87(cpu)?;
        }
        self.copy_table(bus)?;
        let mut out = Out::default();
        let mut call = {
            let mut shared = self.shared.try_borrow_mut().map_err(|_| Failure::State)?;
            module.0.call_resumable(&mut shared.store, i64::try_from(run.budget).unwrap_or(i64::MAX))?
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
        let mut state = [0; abi::INTEGER_LEN];
        self.state_read(0, &mut state)?;
        let returned = abi::decode(&state, cpu).ok_or(Failure::State)?;
        if run.sync.simd {
            self.read_simd(cpu)?;
        }
        if run.sync.x87 {
            self.read_x87(cpu)?;
        }
        Ok(Called { code: number, steps: returned.steps, optimized_steps: returned.optimized_steps, trap: returned.trap, fault: out.fault, unlinked: out.unlinked, running: returned.running })
    }
}