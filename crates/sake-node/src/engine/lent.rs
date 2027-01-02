//! 呼び返しの間だけ貸す、ゲストのメモリと演算。

use sake_node_core::wire::Width;

use super::*;

/// 受け渡しの領域の大きさ (abi の SCRATCH から先のバイト数と同じ)。
pub const SCRATCH_LEN: usize = 32;

/// アクセスの結果と、import が返す番号 (読み出しなら 0 か 1、書き込みなら [`Stored`] の番号)。
type Accessed<A> = (Result<(), MemFault<A>>, i32);

/// ブロックの呼び出しの間だけ貸したゲストのメモリ。
#[derive(Clone, Copy)]
pub(super) struct Lent<A, P> {
    /// `&mut B` から作った指し先。
    pub(super) bus: *mut (),
    /// `B` に戻してアクセスする関数。書き込みなら、その結果を [`Stored`] の番号にもする。
    pub(super) access: fn(*mut (), bool, A, &mut [u8], &Running<A, P>) -> Accessed<A>,
    /// 呼び出しが持つ入口のブロックの命令から作った指し先。
    pub(super) code: *const Running<A, P>,
    /// 呼び出しが受け取った `&Chain` から作った指し先 (つないだブロックの命令)。
    pub(super) chain: *const Chain<A, P>,
    /// 64 ビットのブロックの `env.compute` の答え (32 ビットのブロックは呼ばない)。
    pub(super) compute: Compute,
}

/// 番号と三つの引数の演算の答え ([`sake_wasm::wide::answer`])。
type Compute = fn(u32, [u64; 3]) -> Option<u64>;

/// 呼び出しの間だけ置く [`Lent`]。
type Lending<A, P> = Cell<Option<Lent<A, P>>>;

std::thread_local! {
    pub(super) static LENT: Lending<u32, Page> = const { Cell::new(None) };
    pub(super) static WIDE_LENT: Lending<Addr64, WidePage> = const { Cell::new(None) };
    pub(super) static FAULT: Cell<Option<MemFault>> = const { Cell::new(None) };
    /// 呼び出しの間に、書き込みが見張った頁を書いてつなぎを外した。
    pub(super) static UNLINKED: Cell<bool> = const { Cell::new(false) };
    /// メモリの import の受け渡しの領域。JavaScript がブロックの記憶との間で写す。
    pub(crate) static SCRATCH: RefCell<[u8; SCRATCH_LEN]> = const { RefCell::new([0; SCRATCH_LEN]) };
}

/// 貸した `bus` (型 `B`) でアクセスする。結果と、`store` の結果の番号 (読み出しなら 0 か 1)。
#[flux_rs::spec(fn<A, P, B>(*mut (), bool, A, &mut [u8], &Running<A, P>) -> Accessed<A>)]
pub(super) fn access<A: Address, P: PageOf<A>, B: Backing<A, P>>(bus: *mut (), load: bool, addr: A, data: &mut [u8], code: &Running<A, P>) -> Accessed<A> {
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
        let wide = u32::clamped(data.len());
        let number = Stored::of(&done, addr, wide, code.clone(), bus).number();
        (done, number)
    }
}

/// 書いたブロックの先頭 `running` の命令: 入口のブロックか、つないだブロック。どちらでもなければ
/// `None` (生成したコードか受け口の誤り)。
pub(super) fn running<A: Linked, P: PageOf<A>>(lent: Lent<A, P>, running: A) -> Option<Running<A, P>> {
    let code = entry(&lent);
    if running == code.span.first.start {
        return Some(code.clone());
    }
    // SAFETY: `chain` は JsEngine::call が受け取った `&Chain` から作り、その呼び出しが返る前に
    // LENT から外す。呼び出しの間、Chain を変える者はいない (Translator は呼び出しを待っている)。
    let chain = unsafe { &*lent.chain };
    chain.running(running)
}

/// 貸した入口のブロックの命令。
const fn entry<A, P>(lent: &Lent<A, P>) -> &Running<A, P> {
    // SAFETY: `code` は JsEngine::call が持つ値を指し、その呼び出しが返る前に LENT から外す。呼び出しの間、
    // その値を変える者はいない。
    unsafe { &*lent.code }
}

/// 貸したメモリ `lending` で、受け渡しの領域の先頭 `len` バイトを読み書きする。
fn transfer<A: Linked, P: PageOf<A>>(lending: &'static LocalKey<Lending<A, P>>, load: bool, addr: A, len: u32, running_at: A) -> Option<Accessed<A>> {
    let lent = lending.with(Cell::get)?;
    let code = if load { entry(&lent).clone() } else { running(lent, running_at)? };
    let len = usize::try_from(len).ok().filter(|len| *len <= SCRATCH_LEN)?;
    SCRATCH.with(|scratch| {
        let mut scratch = scratch.try_borrow_mut().ok()?;
        Some((lent.access)(lent.bus, load, addr, scratch.get_mut(..len)?, &code))
    })
}

/// ブロックのメモリの import (`load` なら読み、でなければ書く)。結果は `load` なら 0 か 1、
/// `store` なら [`Stored`] の番号。書き込みは、書いたブロックの先頭 `running` の命令に照らす。
/// 貸したメモリが無い (ブロックの呼び出しの外)、または `running` がどのブロックでもないなら -1。
///
/// # 契約
/// - 後: ブロックのメモリの import: 受け渡しの領域の先頭 `len` バイトで読み書きし、`load` なら 0 か 1、書き込みなら Stored の番号を返す。失敗は FAULT に残す。貸したメモリが無い、`running_at` がどのブロックでもない、`len` が領域を越える、領域を借りられないなら -1 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub(crate) fn memory(load: bool, addr: u32, len: u32, running_at: u32) -> i32 {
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
pub(crate) fn wide_memory(load: bool, addr: u64, len: u32, running_at: u64) -> i32 {
    match transfer(&WIDE_LENT, load, Addr64::new(addr), len, Addr64::new(running_at)) {
        Some((_, number)) => number,
        None => -1,
    }
}

/// 64 ビットのブロックの `env.compute` の答え。
///
/// # 契約
/// - 拒む: 64 ビットのブロックの呼び出しの外か、知らない演算の番号なら `None`
/// - 後: 動いているブロックの CPU の演算 `code` の答え @test(a_wide_product_on_node_is_computed_by_the_host)
pub(crate) fn wide_compute(code: u32, values: [u64; 3]) -> Option<u64> {
    (WIDE_LENT.with(Cell::get)?.compute)(code, values)
}

/// `jit_load` の、読めなかった答え (どの 32 ビットの値とも違う)。
const FAILED: i64 = 0x1_0000_0000;

/// 受け口の `jit_load`: `len` (1・2・4) バイトを読んだ値、失敗なら 1 << 32、約束に合わない
/// 呼び出しなら -1。
///
/// # 契約
/// - 後: `len` (1・2・4) バイトを読んだ値 (上位は 0)、失敗なら 1 << 32、`len` が他か貸したメモリが無ければ -1 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub(crate) fn load_word(addr: u32, len: u32) -> i64 {
    let Some(width) = Width::of(len) else { return -1 };
    match memory(true, addr, len, 0) {
        0 => SCRATCH.with(|scratch| {
            let Ok(scratch) = scratch.try_borrow() else { return -1 };
            let [b0, b1, b2, b3, ..] = *scratch;
            i64::from(width.read([b0, b1, b2, b3]))
        }),
        1 => FAILED,
        _ => -1,
    }
}

/// 受け口の `jit_store`: `value` の下位 `len` (1・2・4) バイトを、先頭が `running` のブロックの
/// 書き込みとして書く。[`Stored`] の番号、約束に合わない呼び出しなら -1。
///
/// # 契約
/// - 後: `value` の下位 `len` (1・2・4) バイトを、先頭が `running` のブロックの書き込みとして書いた Stored の番号。`len` が他か、領域を借りられないか、memory が断るなら -1 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub(crate) fn store_word(addr: u32, len: u32, value: u32, running: u32) -> i32 {
    if Width::of(len).is_none() {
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
pub(super) fn bases<A, P, B: Backing<A, P>, F: FnOnce() -> usize>(bus: &B, never: F) -> Result<abi::Bases, &'static str> {
    let (table, region) = match bus.fast().filter(|fast| fast.table.slots() == TLB_SLOTS) {
        Some(fast) => (fast.table.host_addr(), fast.region),
        None => (never(), 0),
    };
    Ok(abi::Bases { tlb: u32::try_from(table).map_err(|_| "速い経路の表が sake_node.wasm の記憶の中に無い")?, region })
}

/// ブロックを呼ぶ: 呼び出しの間だけ `lent` を置く。返る理由の番号と、つなぎを外したか。
#[flux_rs::spec(fn<A, P>(&LocalKey<Lending<A, P>>, Lent<A, P>, i32, &mut [u8], u64) -> Result<(i32, bool), &str>)]
pub(super) fn enter<A, P>(lending: &'static LocalKey<Lending<A, P>>, lent: Lent<A, P>, module: i32, state: &mut [u8], budget: u64) -> Result<(i32, bool), &'static str> {
    UNLINKED.with(|cell| cell.set(false));
    lending.with(|cell| cell.set(Some(lent)));
    let number = imports::call(module, state, budget);
    lending.with(|cell| cell.set(None));
    if number < 0 {
        return Err("V8 でブロックの実行が失敗した");
    }
    Ok((number, UNLINKED.with(Cell::get)))
}
