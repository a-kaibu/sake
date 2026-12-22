//! 番地の幅によらない、wasmi の上の実行器の土台: Store と二つの記憶、module の読み込みと解放、速い経路の表の写し、
//! 中断して答えるメモリの import。32 ビットの実行器 ([`crate::Wasmi`]) と 64 ビットの実行器 ([`crate::wide::Wasmi`]) が
//! 共に使う。幅ごとに違うのは、linker に定義する import と、表の一項目の形 ([`Setup`]) だけである。

use core::cell::{Cell, RefCell};
use core::fmt;
use std::rc::Rc;

use sake_guestmem::PageOf;
use sake_guestmem::backing::{Backing, Fast, Filled, Space};
use sake_guestmem::region::{BlockRegion, Region, RegionFull};
use sake_guestmem::tlb::TLB_SLOTS;
use sake_isa::{Address, MemFault};
use sake_wasm::abi::{LINK_SLOTS, LINK_TAGS, Linked, Running, Slot, Stored};
use sake_wasm::batch::{Batch, export_name};
use sake_wasm::dispatch::Chain;
use sake_wasm::helpers::BadCall;
use wasmi::{Error, Linker, Memory, MemoryType, Module, Nullable, Ref, RefType, Store, Table, TableType, TypedFunc, TypedResumableCall, TypedResumableCallHostTrap, Val};

/// 読み込んだブロック: module の `run` (呼び出しのたびに名前で引かない)。
#[derive(Clone, Copy, Debug)]
pub struct Block(pub(crate) TypedFunc<i64, i32>);

/// 中断して答えるメモリのアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Access<A> {
    /// 読み出しか (偽なら書き込み)。
    pub(crate) load: bool,
    /// 番地。
    pub(crate) addr: A,
    /// バイト数。
    pub(crate) len: u32,
}

impl<A: fmt::Debug> fmt::Display for Access<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:x?} {}", if self.load { "load" } else { "store" }, self.addr, self.len)
    }
}

impl<A: fmt::Debug> core::error::Error for Access<A> {}

impl<A: fmt::Debug + Send + Sync + 'static> wasmi::errors::HostError for Access<A> {}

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

/// `env.guest` の先頭にある速い経路の表の写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Copied {
    /// まだ写していない (作り直した直後)。
    Nothing,
    /// 何も載っていない表 (どの項目も [`Setup::never`])。
    Never,
    /// メモリ `space` の、項目の番地 `addr` の表の、変更の番号 `epoch` の内容。
    Table { space: Space, addr: usize, epoch: u64 },
}

/// `bus` の速い経路の表 (領域が `region_at` から始まる、写せるものだけ) と、その全てを写した後の覚え。
///
/// # 契約
/// - 後: `bus` の表が項目の数と領域の先頭の合うものならそれと、その今の内容の覚え。違えば `None` と、何も載っていない表の覚え
///
/// 篩型で絞らない: 領域の始まりはどの値でも (比べるだけ)
#[flux_rs::spec(fn<A, P, B>(&B, u32) -> (Option<Fast>, Copied))]
fn shown<A, P, B: Backing<A, P>>(bus: &B, region_at: u32) -> (Option<Fast<'_>>, Copied) {
    let ours = bus.fast().filter(|fast| fast.table.slots() == TLB_SLOTS && fast.region == region_at);
    let copied = ours.map_or(Copied::Never, |fast| Copied::Table { space: bus.space(), addr: fast.table.host_addr(), epoch: fast.table.epoch() });
    (ours, copied)
}

/// wasmi の Store と、その中のゲストのメモリの領域の記憶。
struct Shared {
    store: Store<()>,
    /// `env.guest`: 先頭の [`Setup::region_at`] バイトは速い経路の表の写し、その後が領域。
    guest: Memory,
}

/// 実行器と領域 ([`WasmiRegion`]) が分け合うもの。
struct Common {
    /// 今の領域の長さ。`env.guest` には前の実行の領域が残りうるので、記憶の長さとは別に持つ。
    len: Cell<u64>,
    cell: RefCell<Shared>,
}

/// Wasm の記憶の頁の大きさ。
const WASM_PAGE: u64 = 1 << 16;
/// 受け渡しの領域のバイト数の上限 ([`Scratch::bytes`])。メモリの import の一度のアクセスはこれを超えない。
const SCRATCH_LEN: usize = 32;

/// wasmi の実行器の Store の中の領域 ([`Region`])。
pub struct WasmiRegion {
    shared: Rc<Common>,
    /// 領域の始まり ([`Setup::region_at`])。
    base: u32,
}

impl WasmiRegion {
    /// 始まりが `base` で長さが `whole` の領域の `at` から `len` バイトの、`env.guest` の中の範囲。
    ///
    /// # 契約
    /// - 拒む: `at` から `len` バイトが領域か `env.guest` の外へ出る (番地があふれるのも含む) なら `None`
    /// - 後: `env.guest` の中の `base + at` から `len` バイトの範囲
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (外へ出れば拒む)
    #[flux_rs::spec(fn(&Shared, u32, u64, u64, usize) -> Option<core::ops::Range<usize>>)]
    fn span(shared: &Shared, base: u32, whole: u64, at: u64, len: usize) -> Option<core::ops::Range<usize>> {
        if at.checked_add(u64::try_from(len).ok()?)? > whole {
            return None;
        }
        let start = usize::try_from(u64::from(base).checked_add(at)?).ok()?;
        let end = start.checked_add(len)?;
        (end <= shared.guest.data(&shared.store).len()).then_some(start..end)
    }
}

impl Region for WasmiRegion {
    ///
    /// 篩型で絞らない: 長さはどの値でも (伸ばせなければ拒む)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), RegionFull>)]
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| RegionFull)?;
        let Shared { store, guest } = &mut *shared;
        let have = u64::try_from(guest.data(&*store).len()).map_err(|_| RegionFull)?;
        let want = u64::from(self.base).checked_add(len).ok_or(RegionFull)?;
        if want > have {
            let pages = want.saturating_sub(have).div_ceil(WASM_PAGE);
            guest.grow(&mut *store, pages).map_err(|_| RegionFull)?;
        }
        // 前の実行の領域が使った所には、その内容が残っている。
        if len > self.shared.len.get() {
            let start = u64::from(self.base).saturating_add(self.shared.len.get());
            let old = usize::try_from(start).ok().zip(usize::try_from(want.min(have)).ok()).and_then(|(start, end)| guest.data_mut(&mut *store).get_mut(start..end));
            if let Some(old) = old {
                old.fill(0);
            }
            self.shared.len.set(len);
        }
        Ok(())
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも、切れ端はどの長さでも (外へ出れば偽)
    #[flux_rs::spec(fn(&Self, u64, &mut [u8]) -> bool)]
    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        let Ok(shared) = self.shared.cell.try_borrow() else { return false };
        let Some(range) = Self::span(&shared, self.base, self.shared.len.get(), at, out.len()) else { return false };
        shared.guest.data(&shared.store).get(range).is_some_and(|bytes| {
            out.copy_from_slice(bytes);
            true
        })
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも、切れ端はどの長さでも (外へ出れば偽)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> bool)]
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let Ok(mut shared) = self.shared.cell.try_borrow_mut() else { return false };
        let Some(range) = Self::span(&shared, self.base, self.shared.len.get(), at, data.len()) else { return false };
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
        let Ok(mut shared) = self.shared.cell.try_borrow_mut() else { return false };
        let Some(range) = usize::try_from(len).ok().and_then(|len| Self::span(&shared, self.base, self.shared.len.get(), at, len)) else { return false };
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(store).get_mut(range).is_some_and(|bytes| {
            bytes.fill(0);
            true
        })
    }
}

impl BlockRegion for WasmiRegion {
    ///
    /// 篩型で絞らない: 欄を返すだけ (始まりはどの値でもよい)
    #[flux_rs::spec(fn(&Self) -> u32)]
    fn base(&self) -> u32 {
        self.base
    }
}

/// # 契約
/// - 拒む: 長さが負なら wasmi の誤り
/// - 後: 常に `Err`。長さが負でなければ中断の誤り (`Access`: 読みか書きか、番地、長さ) で呼び出しを止める
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と長さはどの値でも (中断の誤りに載せるだけ)
#[flux_rs::spec(fn(bool, A, i32) -> Result<i32, Error>)]
pub(crate) fn suspend<A: fmt::Debug + Send + Sync + 'static>(load: bool, addr: A, len: i32) -> Result<i32, Error> {
    let len = u32::try_from(len).map_err(|_| Error::new("負の長さ"))?;
    Err(Error::host(Access { load, addr, len }))
}

/// 幅ごとに違う所。
#[derive(Clone, Copy)]
pub(crate) struct Setup {
    /// どの頁とも一致しない、表の一項目のバイト列 (長さは一項目の長さ)。
    pub(crate) never: &'static [u8],
    /// `env.guest` の中の領域の始まり (その前に速い経路の表の写しを置く。Wasm の頁の境)。
    pub(crate) region_at: u32,
    /// つなぎの module を作る ([`sake_wasm::chain`])。
    pub(crate) chain: fn() -> Option<Vec<u8>>,
    /// ブロックが import する、つなぎの module の関数の名前。
    pub(crate) exports: &'static [&'static str],
    /// ブロックの module が import する関数 (記憶とつなぎの関数の他) を linker に定義する。
    pub(crate) define: fn(&mut Linker<()>) -> Result<(), Failure>,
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
/// - 後: 新しい Store、内容が `guest_bytes` の `env.guest` (少なくとも `setup.region_at` バイト)、空のつなぎの表、全ての import を定義した linker
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (記憶の初めの内容)
#[flux_rs::spec(fn(&[u8], Setup) -> Result<Parts, Failure>)]
fn build(guest_bytes: &[u8], setup: Setup) -> Result<Parts, Failure> {
    let engine = wasmi::Engine::default();
    let mut store = Store::new(&engine, ());
    let memory = Memory::new(&mut store, MemoryType::new(1, None))?;
    let pages = u64::try_from(guest_bytes.len()).map_err(|_| Failure::State)?.div_ceil(WASM_PAGE).max(u64::from(setup.region_at).div_ceil(WASM_PAGE));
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
    let chain = chaining.instantiate_and_start(&mut store, &Module::new(&engine, (setup.chain)().ok_or(Failure::State)?)?)?;
    for name in setup.exports {
        linker.define("env", name, chain.get_func(&store, name).ok_or(Failure::State)?)?;
    }
    (setup.define)(&mut linker)?;
    Ok(Parts { engine, linker, memory, links, shared: Shared { store, guest } })
}

/// 状態の記憶の中の、メモリの import が値を受け渡す領域。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scratch {
    /// 先頭。
    pub(crate) at: u32,
    /// バイト数 ([`SCRATCH_LEN`] 以下)。
    pub(crate) bytes: u32,
}

/// 番地の幅が決める、状態の記憶の置き場所。
pub(crate) trait Placed: Linked + Send + Sync + 'static {
    /// メモリの import の受け渡しの領域。
    const SCRATCH: Scratch;

    /// 走っているブロックの先頭。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶を読めなければ失敗
    /// - 後: 状態の記憶に置かれた、走っているブロックの先頭 @test(a_write_through_an_alias_rewrites_the_running_block)
    fn running(machine: &Machine) -> Result<Self, Failure>;
}

/// ブロックの呼び出しの結果。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Outcome<A> {
    /// 返った理由の番号。
    pub(crate) code: i32,
    /// 最後に失敗したメモリのアクセス。
    pub(crate) fault: Option<MemFault<A>>,
    /// 書き込みが見張った頁を書いたので、途中でつなぎを全て外した。
    pub(crate) unlinked: bool,
}

/// 中断したアクセスの答え。
#[derive(Clone, Copy, Debug)]
struct Answer<A> {
    /// import の返り値。
    status: i32,
    /// アクセスの失敗。
    fault: Option<MemFault<A>>,
    /// 見張った頁を書いた。
    watched: bool,
}

/// ブロックの呼び出しの進み。
enum Turn<A> {
    /// 返った (返り値)。
    Done(i32),
    /// メモリの import が中断した。答えを [`Machine::resume`] に渡す。
    Asked(Access<A>, TypedResumableCallHostTrap<i32>),
}

/// # 契約
/// - 拒む: 燃料切れか、メモリの import の中断でないなら `State`
/// - 後: 呼び出しの進み
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 理由の番号はどの値でも
#[flux_rs::spec(fn<A>(TypedResumableCall<i32>) -> Result<Turn<A>, Failure>)]
fn turn<A: Copy + fmt::Debug + Send + Sync + 'static>(call: TypedResumableCall<i32>) -> Result<Turn<A>, Failure> {
    match call {
        TypedResumableCall::Finished(number) => Ok(Turn::Done(number)),
        TypedResumableCall::HostTrap(trap) => {
            let access = *trap.host_error().downcast_ref::<Access<A>>().ok_or(Failure::State)?;
            Ok(Turn::Asked(access, trap))
        }
        TypedResumableCall::OutOfFuel(_) => Err(Failure::State),
    }
}

/// wasmi の上の実行器の土台。
///
/// 読み込んだ module は wasmi の Store (と Engine) が持ち、一つずつは解放できない。そこで、返されて
/// いない module が無くなったら Store と Engine を作り直して全てを解放する。持っているバイト数 (held) は、作り直してから
/// 読み込んだ module の合計である (返された分も含む)。
pub(crate) struct Machine {
    setup: Setup,
    engine: wasmi::Engine,
    linker: Linker<()>,
    /// Store と、ゲストのメモリの領域 (`env.guest`)。領域 ([`WasmiRegion`]) と分け合う。
    shared: Rc<Common>,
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

impl Machine {
    /// # 契約
    /// - 拒む: wasmi が記憶や import を作れなければ失敗
    /// - 後: 何も読み込んでいない土台 @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 失敗: 何も変えない @test(baseline_blocks_with_the_fast_path_run_the_same)
    pub(crate) fn new(setup: Setup) -> Result<Machine, Failure> {
        let Parts { engine, linker, memory, links, shared } = build(&[], setup)?;
        Ok(Machine { setup, engine, linker, shared: Rc::new(Common { len: Cell::new(0), cell: RefCell::new(shared) }), memory, links, linked: Vec::new(), broken: false, live: 0, held: 0, copied: Copied::Nothing })
    }

    /// Store を作り直す (読み込んだ module を全て解放する)。今の領域の内容は写して残し、
    /// 領域 ([`Machine::region`]) は新しい Store を見る。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または新しい Store を作れなければ失敗
    /// - 後: 新しい Store の上に作り直し、今の領域の内容を写して残す。読み込んだ数・持つバイト数・つなぎは 0。間に並ぶのは前と新しいゲストのメモリだけ @test(sake-wasmi::rebuild a_rebuild_holds_the_old_and_the_new_guest_memory_and_nothing_more)
    /// - 変える: self.engine, self.linker, self.memory, self.links, self.linked, self.broken, self.live, self.held, self.copied
    /// - 失敗: 何も変えない
    fn rebuild(&mut self) -> Result<(), Failure> {
        let common = Rc::clone(&self.shared);
        let used = usize::try_from(u64::from(self.setup.region_at).saturating_add(common.len.get())).map_err(|_| Failure::State)?;
        let mut shared = common.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        // 前の Store のゲストのメモリから直に写す (別の Vec へ一度写すと、作り直しの間にゲストのメモリが三つ並ぶ)。
        let whole = shared.guest.data(&shared.store);
        let Parts { engine, linker, memory, links, shared: fresh } = build(whole.get(..used).unwrap_or(whole), self.setup)?;
        *shared = fresh;
        drop(shared);
        (self.engine, self.linker, self.memory, self.links) = (engine, linker, memory, links);
        (self.linked, self.broken, self.live, self.held, self.copied) = (Vec::new(), false, 0, 0, Copied::Nothing);
        Ok(())
    }

    /// まとめた module を読み込む ([`sake_wasm::dispatch::Loader::instantiate`])。
    ///
    /// # 契約
    /// - 拒む: wasmi が module を読み込めなければ失敗
    /// - 後: `batch` の関数の順のブロック
    /// - 変える: self.held, self.linker, self.live, self.shared
    /// - 失敗: 変えうる self.linker, self.shared — Store を借りるだけで、読み込めなかった module は数えない
    pub(crate) fn instantiate(&mut self, batch: &Batch) -> Result<Vec<Block>, Failure> {
        // wasmi の Module::new が検証する (前に別の検証器で検証し直さない)。
        let module = Module::new(&self.engine, batch.bytes())?;
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        let instance = self.linker.instantiate_and_start(&mut shared.store, &module)?;
        let runs = (0..batch.count()).map(|index| instance.get_typed_func::<i64, i32>(&shared.store, &export_name(index)).map(Block)).collect::<Result<Vec<Block>, _>>()?;
        self.live = self.live.saturating_add(runs.len());
        self.held = self.held.saturating_add(batch.bytes().len());
        Ok(runs)
    }

    /// 返された module を一つ数え、残りが無ければ作り直す。
    ///
    /// # 契約
    /// - 後: 返されていない module が無くなれば作り直す。作り直せなければ、持ったまま次に返されるのを待つ (held はそのまま数える)
    /// - 変える: self
    pub(crate) fn release(&mut self) {
        self.live = self.live.saturating_sub(1);
        if self.live == 0 && self.held > 0 {
            // 作り直しの途中で失敗しても、Store は前のまま (置き換えは最後に一度だけ行う)。
            self.rebuild().ok();
        }
    }

    /// # 契約
    /// - 後: 作り直してから読み込んだ module の Wasm のバイト数
    ///
    /// 篩型で絞らない: 個数はどの値でも (表の数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(crate) const fn held(&self) -> usize {
        self.held
    }

    /// # 契約
    /// - 後: ゲストのメモリの空の領域。伸ばした所は、前の領域の内容が残っていても 0 (Store を作り直しても同じ内容を見る)。前に渡した領域は長さ 0 になり、内容は次に作り直すときに捨てる @test(the_next_region_starts_with_zeros)
    /// - 変える: self.shared
    pub(crate) fn region(&self) -> WasmiRegion {
        self.shared.len.set(0);
        WasmiRegion { shared: Rc::clone(&self.shared), base: self.setup.region_at }
    }

    /// ブロック `module` をつなぎの表の欄 `slot` に置き、欄の印を `tag` (先頭の番地のバイト列) にする。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶か表に書けなければ失敗
    /// - 後: 欄 `slot` に `module` の関数を置き、その印を `tag` にし、置いた欄を覚える
    /// - 変える: self.linked, self.links, self.shared
    /// - 失敗: 変えうる self.links, self.shared — 欄の印だけを書いたかもしれない。印と関数が揃わない欄へは移らない
    ///
    /// 篩型で絞らない: 印はどのバイト列でも (表へ載せるだけ)
    #[flux_rs::spec(fn(&mut Self, Slot, &[u8], Block) -> Result<(), Failure>)]
    pub(crate) fn link(&mut self, slot: Slot, tag: &[u8], module: Block) -> Result<(), Failure> {
        let slot = slot.index();
        let at = u32::try_from(tag.len()).ok().and_then(|len| slot.checked_mul(len)).and_then(|at| at.checked_add(LINK_TAGS)).ok_or(Failure::State)?;
        self.state_write(at, tag)?;
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Val(*module.0.func()))).map_err(|error| Failure::Wasmi(Error::from(error)))?;
        drop(shared);
        self.linked.push(slot);
        Ok(())
    }

    /// つなぎの表を空にする。空にできなかったら (欄の番号か関数の型が表に合わない)、以後の呼び出しは全て失敗にする
    /// (つないだままのブロックへ移らせない)。
    ///
    /// # 契約
    /// - 後: つなぎの表が空か、以後の呼び出しが全て失敗する
    /// - 変える: self.broken, self.linked, self.links, self.shared
    pub(crate) fn unlink(&mut self) {
        if self.clear().is_err() {
            self.broken = true;
        }
    }

    /// つなぎの表の置いた欄を全て空にする。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、またはつなぎの表の欄を空にできなければ失敗
    /// - 後: つなぎの表の置いた欄を全て空にし、置いた欄の並びを空にする
    /// - 変える: self.linked, self.links, self.shared
    /// - 失敗: 変えうる self.linked, self.links — 並びは先に空にするので、空にしきれなかった欄が表に残りうる。上は以後の呼び出しを全て失敗にする (`broken`)
    fn clear(&mut self) -> Result<(), Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        for slot in self.linked.drain(..) {
            self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Null)).map_err(|error| Failure::Wasmi(Error::from(error)))?;
        }
        Ok(())
    }

    /// ブロック `block` を実行量 `budget` で呼び、返るまで、中断したアクセスにゲストのメモリで答える。書き込みは、状態の記憶が
    /// 指す走っているブロック (入口のブロック `code` か、`chain` につないだブロック) に照らす。見張った頁を書いたら、その場で
    /// つなぎを全て外す。
    ///
    /// # 契約
    /// - 前: `block` はこの土台が読み込んで返されていないもの。状態の記憶は書いてある @caller
    /// - 拒む: つなぎを外せなかった後、受け渡しの領域を越える長さ、状態の記憶を読み書きできない、走っているブロックが分からない、表を写せない、つなぎを外せない、または wasmi が失敗すれば失敗
    /// - 後: 返った理由の番号と、最後に失敗したアクセスと、つなぎを外したか
    /// - 変える: bus, self.copied, self.linked, self.links, self.shared
    /// - 失敗: 変えうる bus, self.copied, self.linked, self.links, self.shared — 失敗の前に実行した分。上は実行器ごと誤りとして扱う
    ///
    /// 篩型で絞らない: 実行量はどの値でも
    #[flux_rs::spec(fn<A, P, B>(&mut Self, Block, u64, &mut B, Running<A, P>, &Chain<A, P>) -> Result<Outcome<A>, Failure>)]
    pub(crate) fn run<A: Placed, P: PageOf<A>, B: Backing<A, P>>(&mut self, block: Block, budget: u64, bus: &mut B, code: Running<A, P>, chain: &Chain<A, P>) -> Result<Outcome<A>, Failure> {
        if self.broken {
            return Err(Failure::Unlink);
        }
        self.copy_table(bus)?;
        let (mut fault, mut unlinked) = (None, false);
        let mut turn = self.begin(block, budget)?;
        loop {
            match turn {
                Turn::Done(code) => return Ok(Outcome { code, fault, unlinked }),
                Turn::Asked(access, trap) => {
                    // 答えるときは Store を借りていない (ゲストのメモリの領域も同じ Store の中にある)。
                    let running = if access.load { code } else { self.writing(code, chain)? };
                    let answer = self.answer(access, bus, running, A::SCRATCH)?;
                    if answer.watched {
                        self.clear()?;
                        unlinked = true;
                    }
                    fault = answer.fault.or(fault);
                    turn = self.resume(trap, answer.status)?;
                }
            }
        }
    }

    /// 書き込みを行ったブロックの命令。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶を読めないか、その先頭のブロックをつないでいなければ失敗
    /// - 後: 状態の記憶が指すブロックの命令 (入口のブロックなら `code`)
    /// - 失敗: 何も変えない
    fn writing<A: Placed, P: PageOf<A>>(&self, code: Running<A, P>, chain: &Chain<A, P>) -> Result<Running<A, P>, Failure> {
        let running = A::running(self)?;
        if running == code.span.start { Ok(code) } else { chain.running(running).ok_or(Failure::State) }
    }

    /// `block` を実行量 `budget` で呼び始める。
    ///
    /// # 契約
    /// - 前: `block` はこの土台が読み込んで返されていないもの @caller
    /// - 拒む: wasmi が失敗すれば失敗
    /// - 後: 返ったか、最初のメモリの import で中断したところ
    /// - 変える: self.shared
    /// - 失敗: 変えうる self.shared — 失敗の前に実行した分
    ///
    /// 篩型で絞らない: 実行量はどの値でも (i64 に収まらなければ最大にする)
    #[flux_rs::spec(fn<A>(&Self, Block, u64) -> Result<Turn<A>, Failure>)]
    fn begin<A: Copy + fmt::Debug + Send + Sync + 'static>(&self, block: Block, budget: u64) -> Result<Turn<A>, Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        turn(block.0.call_resumable(&mut shared.store, i64::try_from(budget).unwrap_or(i64::MAX))?)
    }

    /// 中断した呼び出しに `status` を答えて続ける。
    ///
    /// # 契約
    /// - 前: `trap` は、この土台の呼び出しが中断したもの @caller
    /// - 拒む: wasmi が失敗すれば失敗
    /// - 後: 返ったか、次のメモリの import で中断したところ
    /// - 変える: self.shared
    /// - 失敗: 変えうる self.shared — 失敗の前に実行した分
    ///
    /// 篩型で絞らない: 答えはどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<A>(&Self, TypedResumableCallHostTrap<i32>, i32) -> Result<Turn<A>, Failure>)]
    fn resume<A: Copy + fmt::Debug + Send + Sync + 'static>(&self, trap: TypedResumableCallHostTrap<i32>, status: i32) -> Result<Turn<A>, Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        turn(trap.resume(&mut shared.store, &[Val::I32(status)])?)
    }

    /// 中断したアクセスにゲストのメモリで答える。書き込みは、走っているブロックの命令 `running` に照らす。
    ///
    /// # 契約
    /// - 前: 呼び出しが中断したところで、Store を借りていない @caller
    /// - 拒む: 受け渡しの領域を越える長さ、状態の記憶を読み書きできない、または表を写せなければ失敗
    /// - 後: 読みなら `bus` から読んだ値を受け渡しの領域に置き、失敗の有無 (0 か 1) を答える。書きなら受け渡しの領域の値を `bus` へ書き、`Stored` の番号を答える。見張った頁を書いたかとアクセスの失敗を添える
    /// - 変える: bus, self.copied, self.shared
    /// - 失敗: 変えうる bus, self.copied, self.shared — `bus` へ書いた後に状態の記憶や表で失敗しうる。呼び出しは止まり、上は実行器ごと誤りとして扱う
    /// - 順序: `bus` への書き込みは、見張った書き込みの数を比べる前に一度だけ
    fn answer<A: Address, P: PageOf<A>, B: Backing<A, P>>(&mut self, access: Access<A>, bus: &mut B, running: Running<A, P>, scratch: Scratch) -> Result<Answer<A>, Failure> {
        if access.len > scratch.bytes {
            return Err(Failure::State);
        }
        // 受け渡しの領域より長いアクセスは無いので、呼び出しごとに確保せず固定の長さの配列を使う。
        let mut storage = [0u8; SCRATCH_LEN];
        let len = usize::try_from(access.len).map_err(|_| Failure::State)?;
        let buffer = storage.get_mut(..len).ok_or(Failure::State)?;
        let fills = sake_wasm::abi::fills(len);
        if access.load {
            let read = bus.load(access.addr, buffer);
            if read.is_ok() {
                self.state_write(scratch.at, buffer)?;
                if fills {
                    self.missed(bus, access.addr, false)?;
                }
            }
            return Ok(Answer { status: i32::from(read.is_err()), fault: read.err(), watched: false });
        }
        self.state_read(scratch.at, buffer)?;
        let epoch = bus.watch_epoch();
        let written = bus.store(access.addr, buffer);
        let watched = bus.watch_epoch() != epoch;
        if fills && written.is_ok() {
            self.missed(bus, access.addr, true)?;
        }
        Ok(Answer { status: Stored::of(&written, access.addr, access.len, running, bus).number(), fault: written.err(), watched })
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
    pub(crate) fn state_read(&self, at: u32, out: &mut [u8]) -> Result<(), Failure> {
        let shared = self.shared.cell.try_borrow().map_err(|_| Failure::State)?;
        let at = usize::try_from(at).map_err(|_| Failure::State)?;
        let end = at.checked_add(out.len()).ok_or(Failure::State)?;
        // 範囲を先に確かめ、失敗では `out` に書かない。
        let bytes = self.memory.data(&shared.store).get(at..end).ok_or(Failure::State)?;
        out.copy_from_slice(bytes);
        Ok(())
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
    pub(crate) fn state_write(&self, at: u32, data: &[u8]) -> Result<(), Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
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
    pub(crate) fn word(&self, at: u32) -> Result<u32, Failure> {
        let mut bytes = [0; 4];
        self.state_read(at, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 状態の記憶の `at` からの 8 バイト。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶の `at` から 8 バイトを読めなければ失敗
    /// - 後: 状態の記憶の `at` からの 8 バイト (リトルエンディアン)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (外へ出れば拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Result<u64, Failure>)]
    pub(crate) fn word64(&self, at: u32) -> Result<u64, Failure> {
        let mut bytes = [0; 8];
        self.state_read(at, &mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// 速い経路の表の写しを `env.guest` の先頭へ書く。ブロックは呼び出しの間これを引く。表が無い、
    /// 項目の数が違う、または表の領域がこの実行器の領域でなければ、何も載っていない表
    /// ([`Setup::never`]) にする (全てのアクセスが遅い経路を通る)。前に写した表と同じメモリ・同じ番地・
    /// 同じ変更の番号 ([`sake_guestmem::backing::FastTable::epoch`]) なら、写しは今も同じなので写し直さない
    /// (ブロックの呼び出しごとに表の全体を写さない)。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または `env.guest` が表の写しより短ければ失敗
    /// - 後: `env.guest` の先頭に `bus` の速い経路の表の写しがある。使えない表なら何も載っていない表。写したものを self.copied に覚える @test(sake-wasm::differential fast::a_loop_over_data_takes_the_fast_path)
    /// - 変える: self.copied, self.shared
    /// - 失敗: 変えうる self.copied, self.shared — 借りるだけで、表の写しの範囲が無ければ書く前に失敗する (wasmi の `data_mut` は貸すだけ)。覚えは写す前に消す
    fn copy_table<A, P, B: Backing<A, P>>(&mut self, bus: &B) -> Result<(), Failure> {
        let (ours, wanted) = shown(bus, self.setup.region_at);
        if wanted == self.copied {
            return Ok(());
        }
        self.copied = Copied::Nothing;
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        let Shared { store, guest } = &mut *shared;
        let slots = usize::try_from(TLB_SLOTS).map_err(|_| Failure::State)?;
        let bytes = self.setup.never.len();
        let out = guest.data_mut(&mut *store).get_mut(..slots.saturating_mul(bytes)).ok_or(Failure::State)?;
        if ours.is_some_and(|fast| fast.table.copy_to(out)) {
            self.copied = wanted;
        } else {
            for (byte, never) in out.iter_mut().zip(self.setup.never.iter().cycle()) {
                *byte = *never;
            }
            self.copied = Copied::Never;
        }
        Ok(())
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
    #[flux_rs::spec(fn<A, P, B>(&mut Self, &mut B, A, bool) -> Result<(), Failure>)]
    fn missed<A, P, B: Backing<A, P>>(&mut self, bus: &mut B, addr: A, write: bool) -> Result<(), Failure> {
        let current = shown(bus, self.setup.region_at).1 == self.copied;
        let Filled::Only(slot) = bus.missed(addr, write) else { return self.copy_table(bus) };
        let (Some(fast), wanted) = shown(bus, self.setup.region_at) else { return self.copy_table(bus) };
        if !current {
            return self.copy_table(bus);
        }
        let bytes = self.setup.never.len();
        let at = usize::try_from(slot).ok().and_then(|slot| slot.checked_mul(bytes)).ok_or(Failure::State)?;
        let end = at.checked_add(bytes).ok_or(Failure::State)?;
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        let Shared { store, guest } = &mut *shared;
        let out = guest.data_mut(&mut *store).get_mut(at..end).ok_or(Failure::State)?;
        if fast.table.copy_entry(slot, out) {
            self.copied = wanted;
            return Ok(());
        }
        drop(shared);
        self.copy_table(bus)
    }
}
