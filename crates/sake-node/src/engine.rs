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
//!
//! 番地の幅ごとに、JavaScript は状態の記憶・つなぎの表・受け口を一組ずつ使う (欄の印の幅と状態の記憶の置き方が違う)。
//! 実行器 [`JsEngine`] は、作るときに自分の幅の組を JavaScript に使わせる。一度に動く実行器は一つだけである。

use core::cell::{Cell, RefCell};
use core::marker::PhantomData;
use std::collections::BTreeMap;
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
use sake_wasm::wide::dispatch::{Arch, Called as WideCalled, Engine as WideEngine};

use crate::imports;

/// 受け渡しの領域の大きさ (abi の SCRATCH から先のバイト数と同じ)。
pub const SCRATCH_LEN: usize = 32;

/// アクセスの結果と、import が返す番号 (読み出しなら 0 か 1、書き込みなら [`Stored`] の番号)。
type Accessed<A> = (Result<(), MemFault<A>>, i32);

/// ブロックの呼び出しの間だけ貸したゲストのメモリ。
#[derive(Clone, Copy)]
struct Lent<A, P> {
    /// `&mut B` から作った指し先。
    bus: *mut (),
    /// `B` に戻してアクセスする関数。書き込みなら、その結果を [`Stored`] の番号にもする。
    access: fn(*mut (), bool, A, &mut [u8], Running<A, P>) -> Accessed<A>,
    /// 入口のブロックの命令。
    code: Running<A, P>,
    /// 呼び出しが受け取った `&Chain` から作った指し先 (つないだブロックの命令)。
    chain: *const Chain<A, P>,
    /// 64 ビットのブロックの `env.compute` の答え (32 ビットのブロックは呼ばない)。
    compute: Compute,
}

/// 番号と三つの引数の演算の答え ([`sake_wasm::wide::answer`])。
type Compute = fn(u32, u64, u64, u64) -> Option<u64>;

/// 呼び出しの間だけ置く [`Lent`]。
type Lending<A, P> = Cell<Option<Lent<A, P>>>;


thread_local! {
    static LENT: Lending<u32, Page> = const { Cell::new(None) };
    static WIDE_LENT: Lending<Addr64, WidePage> = const { Cell::new(None) };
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
#[flux_rs::spec(fn<A, P, B>(*mut (), bool, A, &mut [u8], Running<A, P>) -> Accessed<A>)]
fn access<A: Address, P: PageOf<A>, B: Backing<A, P>>(bus: *mut (), load: bool, addr: A, data: &mut [u8], code: Running<A, P>) -> Accessed<A> {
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
#[flux_rs::spec(fn<A, P>(Lent<A, P>, A) -> Option<Running<A, P>>)]
fn running<A: Linked, P: PageOf<A>>(lent: Lent<A, P>, running: A) -> Option<Running<A, P>> {
    if running == lent.code.span.start {
        return Some(lent.code);
    }
    // SAFETY: `chain` は JsEngine::call が受け取った `&Chain` から作り、その呼び出しが返る前に
    // LENT から外す。呼び出しの間、Chain を変える者はいない (Translator は呼び出しを待っている)。
    let chain = unsafe { &*lent.chain };
    chain.running(running)
}

/// 貸したメモリ `lending` で、受け渡しの領域の先頭 `len` バイトを読み書きする。
///
/// # 契約
/// - 拒む: 貸したメモリが無い、`running_at` がどのブロックでもない、`len` が領域を越える、領域を借りられないなら `None`
/// - 後: `load` なら `addr` から領域へ読み、でなければ先頭が `running_at` のブロックの書き込みとして領域の内容を書いた、アクセスの結果と番号
///
/// 篩型で絞らない: 番地はどの値でも (幅で回る)
#[flux_rs::spec(fn<A, P>(&LocalKey<Lending<A, P>>, bool, A, u32, A) -> Option<Accessed<A>>)]
fn transfer<A: Linked, P: PageOf<A>>(lending: &'static LocalKey<Lending<A, P>>, load: bool, addr: A, len: u32, running_at: A) -> Option<Accessed<A>> {
    let lent = lending.with(Cell::get)?;
    let code = if load { lent.code } else { running(lent, running_at)? };
    let len = usize::try_from(len).ok().filter(|len| *len <= SCRATCH_LEN)?;
    SCRATCH.with(|scratch| {
        let mut scratch = scratch.try_borrow_mut().ok()?;
        Some((lent.access)(lent.bus, load, addr, scratch.get_mut(..len)?, code))
    })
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
    let Some((done, number)) = transfer(&LENT, load, addr, len, running_at) else { return -1 };
    if let Err(fault) = done {
        FAULT.with(|cell| cell.set(Some(fault)));
    }
    number
}

/// 64 ビットのブロックの受け口の `jit_wide_memory` ([`sake_wasm::wide::adapter`])。失敗したアクセスの番地は残さない (統括が、
/// その命令を参照実行器で実行し直して理由を得る)。
///
/// # 契約
/// - 後: 受け渡しの領域の先頭 `len` バイトで読み書きし、`load` なら 0 か 1、書き込みなら Stored の番号を返す。約束に合わない呼び出しなら -1 @test(every_mac_program_on_node_ends_as_on_macos)
///
/// 篩型で絞らない: 番地はどの値でも (64 ビットで回る)
#[flux_rs::spec(fn(bool, u64, u32, u64) -> i32)]
pub fn wide_memory(load: bool, addr: u64, len: u32, running_at: u64) -> i32 {
    transfer(&WIDE_LENT, load, Addr64::new(addr), len, Addr64::new(running_at)).map_or(-1, |(_, number)| number)
}

/// 64 ビットのブロックの `env.compute` の答え。
///
/// # 契約
/// - 拒む: 64 ビットのブロックの呼び出しの外か、知らない演算の番号なら `None`
/// - 後: 動いているブロックの CPU の演算 `code` の答え @test(a_wide_product_on_node_is_computed_by_the_host)
///
/// 篩型で絞らない: 引数はどの値でも (知らない番号は拒む)
#[flux_rs::spec(fn(u32, u64, u64, u64) -> Option<u64>)]
pub fn wide_compute(code: u32, a: u64, b: u64, c: u64) -> Option<u64> {
    (WIDE_LENT.with(Cell::get)?.compute)(code, a, b, c)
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

/// 状態の記憶に書く速い経路の番地。ブロックは sake_node.wasm の記憶を `env.guest` として import
/// するので、表も領域もこの Wasm の記憶の中の番地のまま渡す。表が無いか項目の数が違えば、何も
/// 載っていない表 `never`。番地が 32 ビットに収まらない (Wasm の記憶の中でない) なら失敗。
///
/// # 契約
/// - 拒む: 表か領域の番地が 32 ビットに収まらない (sake_node.wasm の記憶の中でない) なら `Err`
/// - 後: 状態の記憶に書く速い経路の表と領域の番地。表が無いか項目の数が違えば、`never` の答える何も載っていない表の番地と領域 0
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットに収まらなければ拒む)
#[flux_rs::spec(fn<A, P, B, F>(&B, F) -> Result<abi::Bases, &str>)]
fn bases<A, P, B: Backing<A, P>, F: FnOnce() -> usize>(bus: &B, never: F) -> Result<abi::Bases, &'static str> {
    let (table, region) = match bus.fast().filter(|fast| fast.table.slots() == TLB_SLOTS) {
        Some(fast) => (fast.table.host_addr(), fast.region),
        None => (never(), 0),
    };
    Ok(abi::Bases { tlb: u32::try_from(table).map_err(|_| "速い経路の表が sake_node.wasm の記憶の中に無い")?, region })
}

/// ブロックを呼ぶ: 呼び出しの間だけ `lent` を置く。返る理由の番号と、つなぎを外したか。
///
/// # 契約
/// - 前: `lent` の指し先は、この呼び出しが返るまで有効で、他に使う者がいない。`state` はブロックの状態の記憶の長さ @caller
/// - 拒む: V8 でブロックの実行が失敗すれば `Err`
/// - 後: `run(budget)` が返った理由の番号と、呼び出しの間につなぎを外したか。`state` は返った後の状態の記憶
/// - 変える: lending, state
/// - 失敗: 変えうる lending, state — 貸したメモリは外してある。状態の記憶は 呼べなかったなら前のまま
///
/// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
#[flux_rs::spec(fn<A, P>(&LocalKey<Lending<A, P>>, Lent<A, P>, i32, &mut [u8], u64) -> Result<(i32, bool), &str>)]
fn enter<A, P>(lending: &'static LocalKey<Lending<A, P>>, lent: Lent<A, P>, module: i32, state: &mut [u8], budget: u64) -> Result<(i32, bool), &'static str> {
    UNLINKED.with(|cell| cell.set(false));
    lending.with(|cell| cell.set(Some(lent)));
    let number = imports::call(module, state, budget);
    lending.with(|cell| cell.set(None));
    if number < 0 {
        return Err("V8 でブロックの実行が失敗した");
    }
    Ok((number, UNLINKED.with(Cell::get)))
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
    /// つなぎの表に関数を置いた後、まだ外していない。表は JavaScript の Sake が実行をまたいで持つので、
    /// 外す責任はこの実行器にある (Translator のつなぎの記録は、次の実行の新しい Translator には無い)。
    linked: bool,
}

impl<A> JsEngine<A> {
    /// # 契約
    /// - 後: 何も読み込んでいない実行器
    const fn empty() -> JsEngine<A> {
        JsEngine { never: Vec::new(), width: PhantomData, modules: BTreeMap::new(), batches: BTreeMap::new(), next_batch: 0, held: 0, linked: false }
    }

    /// 返されていない module を持ったまま、つなぎを全て外す。
    ///
    /// # 契約
    /// - 後: つなぎの表は空
    /// - 変える: self.linked
    fn cut(&mut self) {
        imports::unlink();
        self.linked = false;
    }
}

impl JsEngine<u32> {
    /// 32 ビットのブロックの実行器。
    ///
    /// # 契約
    /// - 後: 何も読み込んでいない実行器。JavaScript は 32 ビットの組を使う @test(narrow_and_wide_runs_share_one_host)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn() -> JsEngine<u32>)]
    pub fn new() -> JsEngine<u32> {
        imports::narrow();
        JsEngine::empty()
    }
}

impl JsEngine<Addr64> {
    /// CPU `I` の 64 ビットのブロックの実行器。
    ///
    /// # 契約
    /// - 拒む: 受け渡しの領域が Wasm の記憶の中に無いか、V8 が受け口とつなぎの module を読み込めなければ `Err`
    /// - 後: 何も読み込んでいない実行器。JavaScript は `I` のための新しい組を使う @test(narrow_and_wide_runs_share_one_host)
    /// - 失敗: 何も変えない @test(narrow_and_wide_runs_share_one_host)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn<I>() -> Result<JsEngine<Addr64>, &str>)]
    pub fn wide<I: Arch>() -> Result<JsEngine<Addr64>, &'static str> {
        const REFUSED: &str = "V8 が 64 ビットのブロックの受け口を読み込めなかった";
        let scratch = u32::try_from(SCRATCH.with(RefCell::as_ptr).addr()).map_err(|_| REFUSED)?;
        let chain = sake_wasm::chain::wide_module::<I>().ok_or(REFUSED)?;
        if imports::wide(&sake_wasm::wide::adapter::module(scratch), &chain) < 0 {
            return Err(REFUSED);
        }
        Ok(JsEngine::empty())
    }
}

impl<A> Drop for JsEngine<A> {
    /// つなぎの表を空にしてから、返されていない module も JavaScript に返す (実行器を捨てたら、次の実行は
    /// 同じ表から前の実行の翻訳へ移れない。レビュー ada52fb7 §1 P1)。
    fn drop(&mut self) {
        imports::unlink();
        for module in core::mem::take(&mut self.modules).into_keys() {
            imports::release(module);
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
    ///
    /// # 契約
    /// - 後: (下の 32 ビット, 上の 32 ビット)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(Self) -> (u32, u32))]
    fn halves(self) -> (u32, u32);
}

impl Tag for u32 {
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(Self) -> (u32, u32))]
    fn halves(self) -> (u32, u32) {
        (self, 0)
    }
}

impl Tag for Addr64 {
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(Self) -> (u32, u32))]
    fn halves(self) -> (u32, u32) {
        let [a, b, c, d, e, f, g, h] = self.get().to_le_bytes();
        (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]))
    }
}

impl<A: Tag> Loader<A> for JsEngine<A> {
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
            self.cut();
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
    #[flux_rs::spec(fn(&mut Self, abi::Slot, A, &i32) -> Result<(), &str>)]
    fn link(&mut self, slot: abi::Slot, start: A, module: &i32) -> Result<(), &'static str> {
        if imports::link(*module, slot.index(), start.halves()) < 0 {
            return Err("V8 がブロックをつなぎの表に置けなかった");
        }
        self.linked = true;
        Ok(())
    }

    fn unlink(&mut self) {
        self.cut();
    }
}

impl Engine for JsEngine<u32> {
    ///
    /// 篩型で絞らない: 整数はどの値でも (JavaScript との境界の符号を写すだけ)
    #[flux_rs::spec(fn<B>(&mut Self, &i32, &mut Cpu, &mut B, abi::Run, Running, &Chain) -> Result<Called, &str>)]
    fn call<B: Backing>(&mut self, module: &i32, cpu: &mut Cpu, bus: &mut B, run: abi::Run, code: Running, chain: &Chain) -> Result<Called, &'static str> {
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
        let lent = Lent { bus: core::ptr::from_mut(bus).cast::<()>(), access: access::<u32, Page, B>, code, chain: core::ptr::from_ref(chain), compute: |_, _, _, _| None };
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
    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<B>(&mut Self, &i32, &mut I::Cpu, &mut B, u64, Running<Addr64, WidePage>, &Chain<Addr64, WidePage>) -> Result<WideCalled, &str>)]
    fn call<B: Backing<Addr64, WidePage>>(&mut self, module: &i32, cpu: &mut I::Cpu, bus: &mut B, budget: u64, code: Running<Addr64, WidePage>, chain: &Chain<Addr64, WidePage>) -> Result<WideCalled, &'static str> {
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
