//! 翻訳したブロックを V8 で動かす実行器。
//!
//! ブロックの module は JavaScript が `WebAssembly.Instance` にする。ブロックのメモリの import は
//! JavaScript を通して [`memory`] に、演算の import は [`crate::exports`] の helper に返ってくる。
//! [`memory`] がゲストのメモリに触れられるのは、[`JsEngine::call`] がブロックを呼んでいる間
//! だけである: その間だけ、呼び出しが受け取った `&mut B` を [`Lent`] として置き、返る前に外す。
//!
//! つなぎの表 (`env.links`) は JavaScript の `WebAssembly.Table` で、それを import するのはつなぎの
//! module ([`sake_wasm::chain`]) だけ (ブロックはその `env.chain` を import する)。欄と印は
//! [`imports::link`] が置き、[`imports::unlink`] が全て空にする。書き込みは、書いたブロックの先頭
//! (状態の記憶の RUNNING。受け口が渡す) で、入口のブロックか、つないだブロックの
//! 命令 ([`Chain`]) に照らす。
//!
//! 番地の幅ごとに、JavaScript は状態の記憶・つなぎの表・受け口を一組ずつ使う (欄の印の幅と状態の記憶の置き方が違う)。
//! 実行器 [`JsEngine`] は、作るときに自分の幅の組を JavaScript に使わせる。一度に動く実行器は一つだけである。

use core::cell::{Cell, RefCell};
use core::marker::PhantomData;
use sake_num::Clamped;
use sake_ordered::BTreeMap;
use std::thread::LocalKey;

use sake_cpu::Cpu;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::{LinearRegion, RegionSource};
use sake_guestmem::tlb::{TLB_SLOTS, WIDE_ENTRY_BYTES};
use sake_guestmem::{Page, PageOf, WidePage};
use sake_isa::{Addr64, Address, MemFault};
use sake_wasm::abi::{self, Linked, Running, Stored};
use sake_wasm::batch::Batch;
use sake_wasm::dispatch::{Called, Chain, Engine, Loader};
use sake_wasm::links::Placements;
use sake_wasm::wide::dispatch::{Arch, Called as WideCalled, Engine as WideEngine};

use crate::imports;
mod lent;
use lent::{FAULT, LENT, Lent, WIDE_LENT, access, bases, enter};
pub(crate) use lent::{SCRATCH, memory, wide_memory, wide_compute, load_word, store_word};

std::thread_local! {
    /// 今 JavaScript が使っている組の番号 (0 は 32 ビットの組)。
    static ACTIVE: Cell<i32> = const { Cell::new(0) };
}

/// 次からの module の読み込み・呼び出し・つなぎに、組 `side` を使わせる。替わるときだけ JavaScript を呼ぶ。
fn select(side: i32) {
    if ACTIVE.replace(side) != side {
        imports::use_side(side);
    }
}

/// V8 で動かす実行器。module は JavaScript の側の番号 (返した番号は JavaScript が次の module に
/// 使い直し、`WebAssembly.Instance` への参照を消す)。`A` はブロックの番地の幅。
#[derive(Debug)]
pub struct JsEngine<A> {
    /// 64 ビットのブロックが、メモリに表の無いときに引く、何も載っていない表 (要るときに作る)。
    never: Vec<u64>,
    width: PhantomData<fn() -> A>,
    /// 読み込んだ module (ブロックの関数) の番号から、それを読み込んだまとめた module の識別へ。
    modules: BTreeMap<i32, u64>,
    /// まとめた module の識別から、その Wasm のバイト数と、まだ返されていない関数の数へ。V8 は関数が一つでも
    /// 残っていればまとめた module の全体を持つので、最後の関数が返されるまで全体を数える。
    batches: BTreeMap<u64, (usize, usize)>,
    /// 次のまとめた module の識別。
    next_batch: u64,
    /// 返されていない関数のある、まとめた module の Wasm のバイト数の合計。
    held: usize,
    /// つなぎの表に置いてまだ外していない module。表は JavaScript の Sake が実行をまたいで持つので、
    /// 外す責任はこの実行器にある (Translator のつなぎの記録は、次の実行の新しい Translator には無い)。
    placed: Placements<i32>,
    /// JavaScript の側の組の番号 (32 ビットの実行器は 0)。
    side: i32,
}

impl<A> JsEngine<A> {
    /// 何も読み込んでいない実行器。
    const fn empty(side: i32) -> JsEngine<A> {
        JsEngine { never: Vec::new(), width: PhantomData, modules: BTreeMap::new(), batches: BTreeMap::new(), next_batch: 0, held: 0, placed: Placements::new(), side }
    }

    /// 返されていない module を持ったまま、つなぎを全て外す。
    fn cut(&mut self) {
        select(self.side);
        imports::unlink();
        self.placed.clear();
    }
}

impl JsEngine<u32> {
    /// 32 ビットのブロックの実行器。
    ///
    /// # 契約
    /// - 後: 何も読み込んでいない実行器。JavaScript は 32 ビットの組を使う @test(narrow_and_wide_runs_share_one_host)
    pub fn new() -> JsEngine<u32> {
        imports::narrow();
        ACTIVE.set(0);
        JsEngine::empty(0)
    }
}

impl JsEngine<Addr64> {
    /// CPU `I` の 64 ビットのブロックの実行器。
    ///
    /// # 契約
    /// - 拒む: 受け渡しの領域が Wasm の記憶の中に無いか、V8 が受け口とつなぎの module を読み込めなければ `Err`
    /// - 後: 何も読み込んでいない実行器。JavaScript は `I` のための新しい組を使う @test(narrow_and_wide_runs_share_one_host)
    /// - 失敗: 何も変えない @test(narrow_and_wide_runs_share_one_host)
    pub fn wide<I: Arch>() -> Result<JsEngine<Addr64>, &'static str> {
        const REFUSED: &str = "V8 が 64 ビットのブロックの受け口を読み込めなかった";
        let scratch = u32::try_from(SCRATCH.with(RefCell::as_ptr).addr()).map_err(|_| REFUSED)?;
        let chain = sake_wasm::chain::wide_module::<I>().ok_or(REFUSED)?;
        let side = imports::wide(&sake_wasm::wide::adapter::module(scratch), &chain);
        if side < 0 {
            return Err(REFUSED);
        }
        ACTIVE.set(side);
        Ok(JsEngine::empty(side))
    }
}

impl<A> Drop for JsEngine<A> {
    /// つなぎの表を空にしてから、返されていない module も JavaScript に返す (実行器を捨てたら、次の実行は
    /// 同じ表から前の実行の翻訳へ移れない。レビュー ada52fb7 §1 P1)。
    fn drop(&mut self) {
        select(self.side);
        imports::unlink();
        for module in core::mem::take(&mut self.modules).into_keys() {
            imports::release(module);
        }
        if self.side != 0 {
            select(0);
            imports::drop_side(self.side);
        }
    }
}

impl<A> RegionSource for JsEngine<A> {
    type Region = LinearRegion;

    /// sake_node.wasm の線形メモリの中 (ブロックは同じ線形メモリを `env.guest` として import する)。
    fn region(&mut self) -> LinearRegion {
        LinearRegion::default()
    }
}

/// 番地の、つなぎの表の欄の印。
trait Tag: Linked {
    /// 下の 32 ビットと上の 32 ビット (32 ビットの番地なら 0)。
    fn halves(self) -> (u32, u32);
}

impl Tag for u32 {
    fn halves(self) -> (u32, u32) {
        (self, 0)
    }
}

impl Tag for Addr64 {
    fn halves(self) -> (u32, u32) {
        let [a, b, c, d, e, f, g, h] = self.get().to_le_bytes();
        (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]))
    }
}

impl<A: Tag> Loader<A> for JsEngine<A> {
    type Module = i32;
    type Error = &'static str;

    #[flux_rs::spec(fn(&mut Self, &Batch) -> Result<Vec<i32>, &str>)]
    fn instantiate(&mut self, batch: &Batch) -> Result<Vec<i32>, &'static str> {
        select(self.side);
        let mut modules = vec![-1; batch.count()];
        if imports::instantiate(batch.bytes(), &mut modules) < 0 || modules.iter().any(|module| *module < 0) {
            return Err("V8 がブロックの module を読み込めなかった");
        }
        let id = self.next_batch;
        self.next_batch = self.next_batch.wrapping_add(1);
        let bytes = batch.bytes().len();
        self.batches.insert(id, (bytes, modules.len()));
        self.held = self.held.saturating_add(bytes);
        for module in &modules {
            self.modules.insert(*module, id);
        }
        Ok(modules)
    }

    #[flux_rs::spec(fn(&mut Self, i32) -> ())]
    fn release(&mut self, module: i32) {
        // 返す module が表に残っていれば、表から届かなくしてから返す。
        if let Some(slot) = self.placed.remove(module) {
            select(self.side);
            imports::unlink_slot(slot.index());
        }
        if let Some(id) = self.modules.remove(&module)
            && let Some((bytes, live)) = self.batches.get_mut(&id)
        {
            *live = live.saturating_sub(1);
            if *live == 0 {
                self.held = self.held.saturating_sub(*bytes);
                self.batches.remove(&id);
            }
        }
        imports::release(module);
    }

    fn held(&self) -> usize {
        self.held
    }

    #[flux_rs::spec(fn(&mut Self, abi::Slot, A, &i32) -> Result<(), &str>)]
    fn link(&mut self, slot: abi::Slot, start: A, module: &i32) -> Result<(), &'static str> {
        select(self.side);
        if imports::link(*module, slot.index(), start.halves()) < 0 {
            return Err("V8 がブロックをつなぎの表に置けなかった");
        }
        if let Some(other) = self.placed.put(slot, *module) {
            imports::unlink_slot(other.index());
        }
        Ok(())
    }

    fn unlink(&mut self) {
        self.cut();
    }

    fn unlink_slot(&mut self, slot: abi::Slot) {
        select(self.side);
        imports::unlink_slot(slot.index());
        self.placed.empty(slot);
    }
}

impl Engine for JsEngine<u32> {
    #[flux_rs::spec(fn<B>(&mut Self, &i32, &mut Cpu, &mut B, abi::Run, Running, &Chain) -> Result<Called, &str>)]
    fn call<B: Backing>(&mut self, module: &i32, cpu: &mut Cpu, bus: &mut B, run: abi::Run, code: Running, chain: &Chain) -> Result<Called, &'static str> {
        select(self.side);
        let mut state = [0; abi::STATE_LEN];
        let (integer, rest) = state.split_at_mut(abi::INTEGER_LEN);
        let (simd, x87) = rest.split_at_mut(abi::SIMD_LEN);
        integer.copy_from_slice(&abi::encode(cpu, bases(bus, || abi::NEVER_TABLE.as_ptr().addr())?));
        if run.sync.simd {
            simd.copy_from_slice(&abi::encode_simd(cpu));
        }
        if run.sync.x87 {
            x87.copy_from_slice(&abi::encode_x87(cpu));
        }
        FAULT.with(|cell| cell.set(None));
        let lent = Lent { bus: core::ptr::from_mut(bus).cast::<()>(), access: access::<u32, Page, B>, code, chain: core::ptr::from_ref(chain), compute: |_, _| None };
        let (number, unlinked) = enter(&LENT, lent, *module, &mut state, run.budget)?;
        let (integer, rest) = state.split_at(abi::INTEGER_LEN);
        let (simd, x87) = rest.split_at(abi::SIMD_LEN);
        let returned = abi::decode(integer, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        if run.sync.simd {
            abi::decode_simd(simd, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        }
        if run.sync.x87 {
            abi::decode_x87(x87, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        }
        Ok(Called { code: number, steps: returned.steps, optimized_steps: returned.optimized_steps, trap: returned.trap, fault: FAULT.with(Cell::get), unlinked, running: returned.running })
    }
}

impl<I: Arch> WideEngine<I> for JsEngine<Addr64> {
    /// どのブロックも sake_node.wasm の線形メモリを `env.guest` として import する。
    const SHARES_GUEST: bool = true;

    #[flux_rs::spec(fn<B>(&mut Self, &i32, &mut I::Cpu, &mut B, u64, Running<Addr64, WidePage>, &Chain<Addr64, WidePage>) -> Result<WideCalled, &str>)]
    fn call<B: Backing<Addr64, WidePage>>(&mut self, module: &i32, cpu: &mut I::Cpu, bus: &mut B, budget: u64, code: Running<Addr64, WidePage>, chain: &Chain<Addr64, WidePage>) -> Result<WideCalled, &'static str> {
        select(self.side);
        let never = || {
            // 印 1 はどの頁の先頭とも等しくない。
            self.never = (0..TLB_SLOTS * (WIDE_ENTRY_BYTES / 8)).map(|_| 1).collect();
            self.never.as_ptr().addr()
        };
        let mut state = I::encode(cpu, bases(bus, never)?);
        let lent = Lent { bus: core::ptr::from_mut(bus).cast::<()>(), access: access::<Addr64, WidePage, B>, code, chain: core::ptr::from_ref(chain), compute: sake_wasm::wide::answer::<I> };
        let (number, unlinked) = enter(&WIDE_LENT, lent, *module, state.as_mut(), budget)?;
        let steps = I::decode_state(&state, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        Ok(WideCalled { code: number, steps, unlinked })
    }
}
