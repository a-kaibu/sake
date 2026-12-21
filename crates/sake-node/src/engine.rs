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
//! (状態の記憶の RUNNING。受け口と JavaScript が渡す) で、入口のブロックか、つないだブロックの
//! 命令 ([`Chain`]) に照らす。

use core::cell::{Cell, RefCell};

use sake_cpu::Cpu;
use sake_cpu::exec::MemFault;
use std::collections::BTreeMap;

use sake_wasm::abi::{self, Running, Stored};
use sake_wasm::batch::Batch;
use sake_wasm::dispatch::{Called, Chain, Engine};
use sake_guestmem::backing::Backing;
use sake_guestmem::region::{LinearRegion, RegionSource};

use crate::imports;

/// 受け渡しの領域の大きさ (abi の SCRATCH から先のバイト数と同じ)。
pub const SCRATCH_LEN: usize = 32;

/// アクセスの結果と、import が返す番号 (読み出しなら 0 か 1、書き込みなら [`Stored`] の番号)。
type Accessed = (Result<(), MemFault>, i32);

/// ブロックの呼び出しの間だけ貸したゲストのメモリ。
#[derive(Clone, Copy)]
struct Lent {
    /// `&mut B` から作った指し先。
    bus: *mut (),
    /// `B` に戻してアクセスする関数。書き込みなら、その結果を [`Stored`] の番号にもする。
    access: fn(*mut (), bool, u32, &mut [u8], Running) -> Accessed,
    /// 入口のブロックの命令。
    code: Running,
    /// 呼び出しが受け取った `&Chain` から作った指し先 (つないだブロックの命令)。
    chain: *const Chain,
}

thread_local! {
    static LENT: Cell<Option<Lent>> = const { Cell::new(None) };
    static FAULT: Cell<Option<MemFault>> = const { Cell::new(None) };
    /// 呼び出しの間に、書き込みが見張った頁を書いてつなぎを外した。
    static UNLINKED: Cell<bool> = const { Cell::new(false) };
    /// メモリの import の受け渡しの領域。JavaScript がブロックの記憶との間で写す。
    pub static SCRATCH: RefCell<[u8; SCRATCH_LEN]> = const { RefCell::new([0; SCRATCH_LEN]) };
}

/// 貸した `bus` (型 `B`) でアクセスする。結果と、`store` の結果の番号 (読み出しなら 0 か 1)。
///
/// # 契約
/// - 前: `bus` は JsEngine::call が受け取った `&mut B` から作り、その呼び出しの間だけ使う @caller
/// - 後: `load` なら `addr` から `data` へ読み、でなければ `data` を書く。速い経路で引く長さ (abi::fills) で答えられたら頁を速い経路の表に載せる。見張った頁を書いたらつなぎを全て外し、外したことを覚える。(結果, 読み出しなら失敗で 1・成功で 0、書き込みなら Stored の番号)
/// - 変える: bus, data
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B>(*mut (), bool, u32, &mut [u8], Running) -> Accessed)]
fn access<B: Backing>(bus: *mut (), load: bool, addr: u32, data: &mut [u8], code: Running) -> Accessed {
    // SAFETY: `bus` は JsEngine::call が受け取った `&mut B` から作り、その呼び出しが返る前に
    // LENT から外す。呼び出しの間、`&mut B` そのものは使わない (ブロックを呼んでいるだけ)。
    // 一つのスレッドで、呼び返しは入れ子にならない (メモリの import はブロックを呼ばない) ので、
    // ここで作る参照は唯一である。
    let bus = unsafe { &mut *bus.cast::<B>() };
    // 1・2・4・8・16 バイトのアクセスは、速い経路で外れて来た。答えられたら頁を表に載せる (表は sake の
    // メモリの中にあり、ブロックはそこを直に引くので、次からは速い経路で当たる)。
    let fills = sake_wasm::abi::fills(data.len());
    if load {
        let done = bus.load(addr, data);
        if fills && done.is_ok() {
            bus.missed(addr, false);
        }
        let number = i32::from(done.is_err());
        (done, number)
    } else {
        let watched = bus.watch_epoch();
        let done = bus.store(addr, data);
        if bus.watch_epoch() != watched {
            imports::unlink();
            UNLINKED.with(|cell| cell.set(true));
        }
        if fills && done.is_ok() {
            bus.missed(addr, true);
        }
        let wide = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let number = Stored::of(&done, addr, wide, code, bus).number();
        (done, number)
    }
}

/// 書いたブロックの先頭 `running` の命令: 入口のブロックか、つないだブロック。どちらでもなければ
/// `None` (生成したコードか受け口の誤り)。
///
/// # 契約
/// - 前: `lent.chain` は JsEngine::call が受け取った `&Chain` から作り、その呼び出しの間だけ使う @caller
/// - 拒む: `running` が入口のブロックの先頭でも、つないだブロックの先頭でもなければ `None`
/// - 後: 先頭が `running` のブロックの命令 (入口のブロックか、つないだブロック)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn(Lent, u32) -> Option<Running>)]
fn running(lent: Lent, running: u32) -> Option<Running> {
    if running == lent.code.span.start {
        return Some(lent.code);
    }
    // SAFETY: `chain` は JsEngine::call が受け取った `&Chain` から作り、その呼び出しが返る前に
    // LENT から外す。呼び出しの間、Chain を変える者はいない (Translator は呼び出しを待っている)。
    let chain = unsafe { &*lent.chain };
    chain.running(running)
}

/// ブロックのメモリの import (`load` なら読み、でなければ書く)。結果は `load` なら 0 か 1、
/// `store` なら [`Stored`] の番号。書き込みは、書いたブロックの先頭 `running` の命令に照らす。
/// 貸したメモリが無い (ブロックの呼び出しの外)、または `running` がどのブロックでもないなら -1。
///
/// # 契約
/// - 後: ブロックのメモリの import: 受け渡しの領域の先頭 `len` バイトで読み書きし、`load` なら 0 か 1、書き込みなら Stored の番号を返す。失敗は FAULT に残す。貸したメモリが無い、`running_at` がどのブロックでもない、`len` が領域を越える、領域を借りられないなら -1 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn(bool, u32, u32, u32) -> i32)]
pub fn memory(load: bool, addr: u32, len: u32, running_at: u32) -> i32 {
    let Some(lent) = LENT.with(Cell::get) else { return -1 };
    let Some(code) = (if load { Some(lent.code) } else { running(lent, running_at) }) else { return -1 };
    let Some(len) = usize::try_from(len).ok().filter(|len| *len <= SCRATCH_LEN) else { return -1 };
    SCRATCH.with(|scratch| {
        let Ok(mut scratch) = scratch.try_borrow_mut() else { return -1 };
        let Some(data) = scratch.get_mut(..len) else { return -1 };
        let (done, number) = (lent.access)(lent.bus, load, addr, data, code);
        if let Err(fault) = done {
            FAULT.with(|cell| cell.set(Some(fault)));
        }
        number
    })
}

/// 受け口の `jit_load`: `len` (1・2・4) バイトを読んだ値、失敗なら 1 << 32、約束に合わない
/// 呼び出しなら -1。
///
/// # 契約
/// - 後: `len` (1・2・4) バイトを読んだ値 (上位は 0)、失敗なら 1 << 32、`len` が他か貸したメモリが無ければ -1 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32, u32) -> i64)]
pub fn load_word(addr: u32, len: u32) -> i64 {
    if !matches!(len, 1 | 2 | 4) {
        return -1;
    }
    match memory(true, addr, len, 0) {
        0 => SCRATCH.with(|scratch| {
            let Ok(scratch) = scratch.try_borrow() else { return -1 };
            let [b0, b1, b2, b3, ..] = *scratch;
            let word = u32::from_le_bytes([b0, b1, b2, b3]);
            let kept = 1u32.checked_shl(len.saturating_mul(8)).map_or(u32::MAX, |top| top.wrapping_sub(1));
            i64::from(word & kept)
        }),
        1 => 1 << 32,
        _ => -1,
    }
}

/// 受け口の `jit_store`: `value` の下位 `len` (1・2・4) バイトを、先頭が `running` のブロックの
/// 書き込みとして書く。[`Stored`] の番号、約束に合わない呼び出しなら -1。
///
/// # 契約
/// - 後: `value` の下位 `len` (1・2・4) バイトを、先頭が `running` のブロックの書き込みとして書いた Stored の番号。`len` が他か、領域を借りられないか、memory が断るなら -1 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> i32)]
pub fn store_word(addr: u32, len: u32, value: u32, running: u32) -> i32 {
    if !matches!(len, 1 | 2 | 4) {
        return -1;
    }
    let filled = SCRATCH.with(|scratch| {
        let Ok(mut scratch) = scratch.try_borrow_mut() else { return false };
        let Some(head) = scratch.get_mut(..4) else { return false };
        head.copy_from_slice(&value.to_le_bytes());
        true
    });
    if filled { memory(false, addr, len, running) } else { -1 }
}

/// 表を持たないメモリのブロックが引く、何も載っていない表 (sake_node.wasm の記憶の中)。
static NEVER_TABLE: [u32; sake_guestmem::tlb::TLB_WORDS] = abi::NEVER_TABLE;

/// 状態の記憶に書く速い経路の番地。ブロックは sake_node.wasm の記憶を `env.guest` として import
/// するので、表も領域もこの Wasm の記憶の中の番地のまま渡す。表が無いか項目の数が違えば、何も
/// 載っていない表。番地が 32 ビットに収まらない (Wasm の記憶の中でない) なら失敗。
///
/// # 契約
/// - 拒む: 表か領域の番地が 32 ビットに収まらない (sake_node.wasm の記憶の中でない) なら `Err`
/// - 後: 状態の記憶に書く速い経路の表と領域の番地。表が無いか項目の数が違えば、何も載っていない表と領域 0
fn bases<B: Backing>(bus: &B) -> Result<abi::Bases, &'static str> {
    const FAR: &str = "速い経路の表が sake_node.wasm の記憶の中に無い";
    match bus.fast().filter(|fast| fast.table.slots() == sake_guestmem::tlb::TLB_SLOTS) {
        Some(fast) => Ok(abi::Bases { tlb: u32::try_from(fast.table.host_addr()).map_err(|_| FAR)?, region: fast.region }),
        None => Ok(abi::Bases { tlb: u32::try_from(NEVER_TABLE.as_ptr().addr()).map_err(|_| FAR)?, region: 0 }),
    }
}

/// V8 で動かす実行器。module は JavaScript の側の番号 (返した番号は JavaScript が次の module に
/// 使い直し、`WebAssembly.Instance` への参照を消す)。
#[derive(Debug, Default)]
pub struct JsEngine {
    /// 読み込んだ module (ブロックの関数) の番号から、それを読み込んだまとめた module の識別へ。
    modules: BTreeMap<i32, u64>,
    /// まとめた module の識別から、その Wasm のバイト数と、まだ返されていない関数の数へ。V8 は関数が一つでも
    /// 残っていればまとめた module の全体を持つので、最後の関数が返されるまで全体を数える。
    batches: BTreeMap<u64, (usize, usize)>,
    /// 次のまとめた module の識別。
    next_batch: u64,
    /// 返されていない関数のある、まとめた module の Wasm のバイト数の合計。
    held: usize,
    /// つなぎの表に関数を置いた後、まだ外していない。表は JavaScript の Sake が実行をまたいで持つので、
    /// 外す責任はこの実行器にある (Translator のつなぎの記録は、次の実行の新しい Translator には無い)。
    linked: bool,
}

impl Drop for JsEngine {
    /// つなぎの表を空にしてから、返されていない module も JavaScript に返す (実行器を捨てたら、次の実行は
    /// 同じ表から前の実行の翻訳へ移れない。レビュー ada52fb7 §1 P1)。
    fn drop(&mut self) {
        imports::unlink();
        for module in core::mem::take(&mut self.modules).into_keys() {
            imports::release(module);
        }
    }
}

impl RegionSource for JsEngine {
    type Region = LinearRegion;

    /// sake_node.wasm の線形メモリの中 (ブロックは同じ線形メモリを `env.guest` として import する)。
    fn region(&mut self) -> LinearRegion {
        LinearRegion::default()
    }
}

impl Engine for JsEngine {
    type Module = i32;
    type Error = &'static str;

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, &Batch) -> Result<Vec<i32>, &str>)]
    fn instantiate(&mut self, batch: &Batch) -> Result<Vec<i32>, &'static str> {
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

    ///
    /// 篩型で絞らない: 番号はどの値でも (解放するだけ)
    #[flux_rs::spec(fn(&mut Self, i32) -> ())]
    fn release(&mut self, module: i32) {
        // 返す module が表に残っていれば、表から届かなくしてから返す。
        if self.linked {
            self.unlink();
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

    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn held(&self) -> usize {
        self.held
    }

    ///
    /// 篩型で絞らない: 番地はどの値でも (表へ載せるだけ)
    #[flux_rs::spec(fn(&mut Self, abi::Slot, u32, &i32) -> Result<(), &str>)]
    fn link(&mut self, slot: abi::Slot, start: u32, module: &i32) -> Result<(), &'static str> {
        if imports::link(*module, slot.index(), start) < 0 {
            return Err("V8 がブロックをつなぎの表に置けなかった");
        }
        self.linked = true;
        Ok(())
    }

    fn unlink(&mut self) {
        imports::unlink();
        self.linked = false;
    }

    ///
    /// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
    #[flux_rs::spec(fn<B>(&mut Self, &i32, &mut Cpu, &mut B, abi::Run, Running, &Chain) -> Result<Called, &str>)]
    fn call<B: Backing>(&mut self, module: &i32, cpu: &mut Cpu, bus: &mut B, run: abi::Run, code: Running, chain: &Chain) -> Result<Called, &'static str> {
        let mut state = imports::State([0; abi::STATE_LEN]);
        let (integer, rest) = state.0.split_at_mut(abi::INTEGER_LEN);
        let (simd, x87) = rest.split_at_mut(abi::SIMD_LEN);
        integer.copy_from_slice(&abi::encode(cpu, bases(bus)?));
        if run.sync.simd {
            simd.copy_from_slice(&abi::encode_simd(cpu));
        }
        if run.sync.x87 {
            x87.copy_from_slice(&abi::encode_x87(cpu));
        }
        FAULT.with(|cell| cell.set(None));
        UNLINKED.with(|cell| cell.set(false));
        let lent = Lent { bus: core::ptr::from_mut(bus).cast::<()>(), access: access::<B>, code, chain: core::ptr::from_ref(chain) };
        LENT.with(|cell| cell.set(Some(lent)));
        let number = imports::call(*module, &mut state, run.budget);
        LENT.with(|cell| cell.set(None));
        if number < 0 {
            return Err("V8 でブロックの実行が失敗した");
        }
        let (integer, rest) = state.0.split_at(abi::INTEGER_LEN);
        let (simd, x87) = rest.split_at(abi::SIMD_LEN);
        let returned = abi::decode(integer, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        if run.sync.simd {
            abi::decode_simd(simd, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        }
        if run.sync.x87 {
            abi::decode_x87(x87, cpu).ok_or("ブロックの状態の記憶が読めない")?;
        }
        Ok(Called { code: number, steps: returned.steps, optimized_steps: returned.optimized_steps, trap: returned.trap, fault: FAULT.with(Cell::get), unlinked: UNLINKED.with(Cell::get) })
    }
}
