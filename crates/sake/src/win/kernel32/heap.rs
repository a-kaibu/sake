//! ヒープの、実行の文脈からの入口。覚えと規則は `sake_kernel32_core::memory::heaps` にある。

use sake_geom::Span;
use sake_kernel32_core::memory::heaps::global::Blocks;
use sake_kernel32_core::memory::heaps::{Arena, Which};
use sake_winapi::step::Halt;

use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::vm::Maps;
use crate::win::word::Word;
use crate::win::{Env, Windows, state};

pub use sake_kernel32_core::memory::heaps::arena::Resizing;

pub mod seat;
pub mod serial;

const API: &str = "HeapAlloc";

impl Windows {
    /// ヒープと仮想メモリの覚えと、このプロセスの口を借りて `act` を行う。失敗は `api` の終わりにする。
    ///
    /// # Errors
    /// `act` の失敗。
    pub fn with_arena<T>(&mut self, env: &mut Env<'_>, api: &'static str, word: Word, act: impl FnOnce(&mut Arena<'_>) -> Result<T, Halt>) -> Result<T, End> {
        self.arena_step(env, word, act).map_err(|halt| crate::win::kernel32::vm::ended(api, halt))
    }

    /// [`Windows::with_arena`] で、止まる訳を [`Halt`] のまま返す。
    pub(crate) fn arena_step<T>(&mut self, env: &mut Env<'_>, word: Word, act: impl FnOnce(&mut Arena<'_>) -> Result<T, Halt>) -> Result<T, Halt> {
        let id = self.core.process;
        let kernel32 = &mut self.own.kernel32;
        let mut maps = Maps::new(env, id, &mut kernel32.usage);
        act(&mut Arena { heaps: &mut kernel32.heaps, space: &mut kernel32.space, process: &mut maps, id, word })
    }

    /// 動かせるブロックの表とプロセスのヒープを借りて、`act` を一手行う。
    ///
    /// # Errors
    /// `act` の止まる訳を、関数 `api` の止まり方にする。
    pub fn with_blocks<T>(&mut self, env: &mut Env<'_>, api: &'static str, word: Word, act: impl FnOnce(&mut Blocks<'_>) -> Result<T, Halt>) -> Result<T, End> {
        self.blocks_step(env, word, act).map_err(|halt| crate::win::kernel32::vm::ended(api, halt))
    }

    /// [`Windows::with_blocks`] で、止まる訳を [`Halt`] のまま返す。
    pub(crate) fn blocks_step<T>(&mut self, env: &mut Env<'_>, word: Word, act: impl FnOnce(&mut Blocks<'_>) -> Result<T, Halt>) -> Result<T, Halt> {
        let id = self.core.process;
        let kernel32 = &mut self.own.kernel32;
        let mut maps = Maps::new(env, id, &mut kernel32.usage);
        let arena = Arena { heaps: &mut kernel32.heaps, space: &mut kernel32.space, process: &mut maps, id, word };
        act(&mut Blocks { globals: &mut kernel32.globals, arena })
    }

    /// プロセスのヒープのブロックを返す。
    pub fn free_process_block(&mut self, start: u32) -> bool {
        self.own.kernel32.heaps.process.free(start)
    }
}

/// [`Windows::with_arena`] を、呼び出しの文脈で行う。
///
/// # Errors
/// `act` の失敗。
pub fn with_arena<T>(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, act: impl FnOnce(&mut Arena<'_>) -> Result<T, Halt>) -> Result<T, End> {
    let word = needs::word(ctx);
    let (win, env) = ctx.whole();
    win.with_arena(env, api, word, act)
}

/// [`Windows::with_blocks`] を実行の文脈から行う。
///
/// # Errors
/// `act` の止まる訳。
pub fn with_blocks<T>(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, act: impl FnOnce(&mut Blocks<'_>) -> Result<T, Halt>) -> Result<T, End> {
    let word = needs::word(ctx);
    let (win, env) = ctx.whole();
    win.with_blocks(env, api, word, act)
}

/// プロセスのヒープから `size` バイトを確保する。取れなければ `None`。
///
/// # Errors
/// kome の失敗。
pub fn alloc_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    with_arena(ctx, API, |arena| arena.alloc(Which::Process, size, zeroed))
}

/// プロセスのヒープのブロックに頼まれた大きさ。
#[must_use]
pub fn size_of(ctx: &Ctx<'_, '_, Kernel32>, start: u32) -> Option<u32> {
    ctx.dll().heaps.size(Which::Process, start)
}

/// プロセスのヒープのブロックを返す。ブロックでなければ何も変えず `false`。
#[must_use = "使っているブロックでなければ何も変えていない"]
pub(crate) fn free_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32) -> bool {
    ctx.dll_mut().heaps.process.free(start)
}

/// 自分で取ったプロセスのヒープのブロックを返す。
///
/// # Errors
/// ブロックでない (内部の障害)。
pub fn return_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32, what: &'static str) -> Result<(), End> {
    if free_bytes(ctx, start) { Ok(()) } else { Err(state(what)) }
}

/// プロセスのヒープのブロックの大きさを変える。
///
/// # Errors
/// ブロックでないか、kome の失敗。
pub fn resize_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: Va, resizing: Resizing) -> Result<Option<u32>, End> {
    with_arena(ctx, "HeapReAlloc", |arena| arena.resize(Which::Process, start.get(), resizing))
}

/// どの DLL も使う、プロセスのヒープ。
impl<D: DllState> Ctx<'_, '_, D> {
    /// プロセスのヒープから `size` バイトのブロックを取る。中身は前に使ったまま ([`alloc_bytes`])。
    ///
    /// # 契約
    /// - 拒む: 取れなければ `None` (ヒープは前のまま)
    /// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests bstr::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Option<u32>, End>)]
    pub fn heap_alloc(&mut self, size: u32) -> Result<Option<u32>, End> {
        alloc_bytes(&mut self.base(), size, false)
    }

    /// プロセスのヒープから `size` バイトのブロックを取り、0 で埋める ([`alloc_bytes`])。
    ///
    /// # 契約
    /// - 拒む: 取れなければ `None` (ヒープは前のまま)
    /// - 後: 頼まれた大きさの、0 で埋めたブロックの先頭 @test(sake::guests samake::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Option<u32>, End>)]
    pub fn heap_alloc_zeroed(&mut self, size: u32) -> Result<Option<u32>, End> {
        alloc_bytes(&mut self.base(), size, true)
    }

    /// プロセスのヒープの使っているブロック `start` の、頼まれた大きさ ([`size_of`])。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `None`
    /// - 後: 最後に頼まれた大きさ @test(sake::guests sidcheck::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub fn heap_size(&mut self, start: u32) -> Option<u32> {
        size_of(&self.base(), start)
    }

    /// プロセスのヒープの使っているブロック `start` を、中身を保って `len` バイトへ伸縮する ([`resize_bytes`])。
    ///
    /// # 契約
    /// - 前: `start` は使っているブロックの先頭 @caller
    /// - 拒む: 確保できなければ `None` (前のブロックは残る)
    /// - 後: 伸縮したブロックの先頭 @test(sake::guests bstr::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Span<u32>) -> Result<Option<u32>, End>)]
    pub fn heap_resize(&mut self, Span { start, len }: Span<u32>) -> Result<Option<u32>, End> {
        resize_bytes(&mut self.base(), Va::new(start), Resizing { size: len, zeroed: false, may_move: true })
    }

    /// ゲストの渡した番地 `start` がプロセスのヒープのブロックなら返す ([`free_bytes`])。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
    /// - 後: ブロックを空いた範囲に戻して `true` @test(sake::guests bstr::the_default_host_matches_windows)
    #[must_use = "ブロックでない番地の答え方は API ごとに違う。自分で取ったブロックは heap_return で返す"]
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub fn heap_free(&mut self, start: u32) -> bool {
        free_bytes(&mut self.base(), start)
    }

    /// `what` のために自分で取ったブロック `start` を返す ([`return_bytes`])。
    ///
    /// # 契約
    /// - 前: `start` は [`Ctx::heap_alloc`] が返して空けていないブロック @caller
    /// - 拒む: 使っているブロックでなければ内部の不変条件の違反
    /// - 後: ブロックを空いた範囲に戻した @test(sake::guests gdippen::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — ブロックでなければ止まる
    #[flux_rs::spec(fn(&mut Self, u32, &str) -> Result<(), End>)]
    pub fn heap_return(&mut self, start: u32, what: &'static str) -> Result<(), End> {
        return_bytes(&mut self.base(), start, what)
    }
}
