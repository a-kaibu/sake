//! 番地の幅によらない、wasmi の上の実行器の土台: Store と二つの記憶、module の読み込みと解放、速い経路の表の写し、
//! 中断して答えるメモリの import。32 ビットの実行器 ([`crate::Wasmi`]) と 64 ビットの実行器 ([`crate::wide::Wasmi`]) が
//! 共に使う。幅ごとに違うのは、linker に定義する import と、表の一項目の形 ([`Setup`]) だけである。

use core::cell::{Cell, RefCell};
use core::fmt;
use sake_num::Clamped;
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
use wasmi::{Error, Func, Linker, Memory, MemoryType, Module, Nullable, Ref, RefType, Store, Table, TableType, TypedFunc, TypedResumableCall, TypedResumableCallHostTrap, Val};
mod region;
use region::WASM_PAGE;
pub use region::WasmiRegion;
mod failure;
pub(crate) use failure::Access;
pub use failure::Failure;
use failure::shown;
mod state;
mod setup;
pub(crate) use setup::{Setup, Placed};
use setup::{Parts, build};

/// 読み込んだブロック: module の `run` (呼び出しのたびに名前で引かない)。
#[derive(Clone, Copy, Debug)]
pub struct Block(pub(crate) TypedFunc<i64, i32>);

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

/// 受け渡しの領域のバイト数の上限 ([`Scratch::bytes`])。メモリの import の一度のアクセスはこれを超えない。
const SCRATCH_LEN: usize = 32;

/// 常に `Err`。長さが負でなければ中断の誤り (`Access`: 読みか書きか、番地、長さ) で呼び出しを止める。
pub(crate) fn suspend<A: fmt::Debug + Send + Sync + 'static>(load: bool, addr: A, len: i32) -> Result<i32, Error> {
    let len = u32::try_from(len).map_err(|_| Error::new("負の長さ"))?;
    Err(Error::host(Access { load, addr, len }))
}

/// 状態の記憶の中の、メモリの import が値を受け渡す領域。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scratch {
    /// 先頭。
    pub(crate) at: u32,
    /// バイト数 ([`SCRATCH_LEN`] 以下)。
    pub(crate) bytes: u32,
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

/// 呼び出しの進み。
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
    /// ブロックを置いていない欄の関数 ([`sake_wasm::chain::MISS_EXPORT`])。
    miss: Func,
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
        let Parts { engine, linker, memory, links, miss, shared } = build(&[], setup)?;
        Ok(Machine { setup, engine, linker, shared: Rc::new(Common { len: Cell::new(0), cell: RefCell::new(shared) }), memory, links, miss, linked: Vec::new(), broken: false, live: 0, held: 0, copied: Copied::Nothing })
    }

    /// Store を作り直す (読み込んだ module を全て解放する)。今の領域の内容は写して残し、
    /// 領域 ([`Machine::region`]) は新しい Store を見る。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または新しい Store を作れなければ失敗
    /// - 後: 新しい Store の上に作り直し、今の領域の内容を写して残す。読み込んだ数・持つバイト数・つなぎは 0。間に並ぶのは前と新しいゲストのメモリだけ @test(sake-wasmi::rebuild a_rebuild_holds_the_old_and_the_new_guest_memory_and_nothing_more)
    fn rebuild(&mut self) -> Result<(), Failure> {
        let common = Rc::clone(&self.shared);
        let used = usize::try_from(u64::from(self.setup.region_at).saturating_add(common.len.get())).map_err(|_| Failure::State)?;
        let mut shared = common.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        // 前の Store のゲストのメモリから直に写す (別の Vec へ一度写すと、作り直しの間にゲストのメモリが三つ並ぶ)。
        let whole = shared.guest.data(&shared.store);
        let Parts { engine, linker, memory, links, miss, shared: fresh } = build(whole.get(..used).unwrap_or(whole), self.setup)?;
        *shared = fresh;
        drop(shared);
        (self.engine, self.linker, self.memory, self.links, self.miss) = (engine, linker, memory, links, miss);
        (self.linked, self.broken, self.live, self.held, self.copied) = (Vec::new(), false, 0, 0, Copied::Nothing);
        Ok(())
    }

    /// まとめた module を読み込む ([`sake_wasm::dispatch::Loader::instantiate`])。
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
    pub(crate) fn release(&mut self) {
        self.live = self.live.saturating_sub(1);
        if self.live == 0 && self.held > 0 {
            // 作り直しの途中で失敗しても、Store は前のまま (置き換えは最後に一度だけ行う)。
            self.rebuild().ok();
        }
    }

    /// 作り直してから読み込んだ module の Wasm のバイト数。
    pub(crate) const fn held(&self) -> usize {
        self.held
    }

    /// # 契約
    /// - 後: ゲストのメモリの空の領域。伸ばした所は、前の領域の内容が残っていても 0 (Store を作り直しても同じ内容を見る)。前に渡した領域は長さ 0 になり、内容は次に作り直すときに捨てる @test(the_next_region_starts_with_zeros)
    pub(crate) fn region(&self) -> WasmiRegion {
        self.shared.len.set(0);
        WasmiRegion { shared: Rc::clone(&self.shared), base: self.setup.region_at }
    }

    /// ブロック `module` をつなぎの表の欄 `slot` に置き、欄の印を `tag` (先頭の番地のバイト列) にする。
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
    pub(crate) fn unlink(&mut self) {
        if self.clear().is_err() {
            self.broken = true;
        }
    }

    /// つなぎの表の欄 `slot` を空にする。空にできなかったら、以後の呼び出しは全て失敗にする。
    pub(crate) fn unlink_slot(&mut self, slot: Slot) {
        let slot = slot.index();
        let cleared = self.shared.cell.try_borrow_mut().is_ok_and(|mut shared| self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Val(self.miss))).is_ok());
        if !cleared {
            self.broken = true;
        }
        self.linked.retain(|linked| *linked != slot);
    }

    /// つなぎの表の置いた欄を全て空にする。
    fn clear(&mut self) -> Result<(), Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        for slot in self.linked.drain(..) {
            self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Val(self.miss))).map_err(|error| Failure::Wasmi(Error::from(error)))?;
        }
        Ok(())
    }
}
