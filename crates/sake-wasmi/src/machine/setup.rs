//! 機械を組み立てる材料。

use super::*;

/// 幅ごとに違う所。
#[derive(Clone, Copy)]
pub(crate) struct Setup {
    /// どの頁とも一致しない、表の一項目のバイト列 (長さは一項目の長さ)。
    pub(crate) never: &'static [u8],
    /// `env.guest` の中の領域の始まり (その前に速い経路の表の写しを置く。Wasm の頁の境)。
    pub(crate) region_at: u32,
    /// つなぎの module を作る ([`sake_wasm::chain`])。
    pub(crate) chain: fn() -> Option<Vec<u8>>,
    /// ブロックが import する、つなぎの module の関数の名前。無ければ空。
    pub(crate) exports: &'static [&'static str],
    /// ブロックの module が import する関数 (記憶とつなぎの関数の他) を linker に定義する。
    pub(crate) define: fn(&mut Linker<()>) -> Result<(), Failure>,
}

/// 新しい Store の上の実行器の部品。
pub(super) struct Parts {
    pub(super) engine: wasmi::Engine,
    pub(super) linker: Linker<()>,
    pub(super) memory: Memory,
    pub(super) links: Table,
    pub(super) miss: Func,
    pub(super) shared: Shared,
}

/// 新しい Store と、内容が `guest_bytes` (`env.guest` の先頭から) の `env.guest` と、import を全て
/// 定義した linker。
pub(super) fn build(guest_bytes: &[u8], setup: Setup) -> Result<Parts, Failure> {
    let engine = wasmi::Engine::default();
    let mut store = Store::new(&engine, ());
    let memory = Memory::new(&mut store, MemoryType::new(sake_wasm::abi::STATE_PAGES, None))?;
    let pages = u64::try_from(guest_bytes.len()).map_err(|_| Failure::State)?.div_ceil(WASM_PAGE).max(u64::from(setup.region_at).div_ceil(WASM_PAGE));
    let guest = Memory::new(&mut store, MemoryType::new(u32::try_from(pages).map_err(|_| Failure::State)?, None))?;
    guest.data_mut(&mut store).get_mut(..guest_bytes.len()).ok_or(Failure::State)?.copy_from_slice(guest_bytes);
    let mut linker = Linker::new(&engine);
    linker.define("env", "state", memory)?;
    linker.define("env", "guest", guest)?;
    let links = Table::new(&mut store, TableType::new(RefType::Func, LINK_SLOTS, Some(LINK_SLOTS)), Ref::Func(Nullable::Null))?;
    // つなぎの表はつなぎの module が埋め、ブロックの `chain` が引く。
    linker.define("env", "links", links)?;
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
    let miss = chain.get_func(&store, sake_wasm::chain::MISS_EXPORT).ok_or(Failure::State)?;
    Ok(Parts { engine, linker, memory, links, miss, shared: Shared { store, guest } })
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
