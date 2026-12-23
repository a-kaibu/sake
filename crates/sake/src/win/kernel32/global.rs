//! Global と Local のメモリ (kernel32 の `GlobalAlloc`・`GlobalReAlloc`・`GlobalLock`・`GlobalUnlock`・
//! `GlobalHandle`・`GlobalSize`・`GlobalFlags`・`GlobalFree` と、Local の同じ組)。
//!
//! 固定のブロックはプロセスのヒープのブロックそのもので、指し先が手。動かせるブロックは、ヒープに置いた
//! 8 バイトの項目 {旗, 中身の指し先} の 2 語目のアドレスを手にする (手は 8 で割って 4 余る。手から中身の
//! 指し先を読むゲストがいる)。項目の旗の語は Windows 実機と同じ並び (guest/globalmem.golden の *.entry):
//! 使用中 1、動かせる 2、捨てられる 4、捨てた 8、DDE の共有 0x8000、ビット 16 から鍵の数 (8 ビット)。
//! 覚えは sake の側が元で、変えるたびに項目へ書き写す。
//!
//! Global と Local の違いは、捨てられる印の値 (GMEM_DISCARDABLE 0x100、LMEM_DISCARDABLE 0xF00)、DDE の
//! 共有の印 (Global だけ)、固定のブロックの鍵外し (Global は TRUE、Local は FALSE と ERROR_NOT_LOCKED)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::kernel32::heap;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// Global と Local のメモリの関数。
pub static APIS: [Api; 16] = [
    api!(Kernel32, "GlobalAlloc", global_alloc),
    api!(Kernel32, "GlobalReAlloc", global_re_alloc),
    api!(Kernel32, "GlobalLock", global_lock),
    api!(Kernel32, "GlobalUnlock", global_unlock),
    api!(Kernel32, "GlobalHandle", global_handle),
    api!(Kernel32, "GlobalSize", global_size),
    api!(Kernel32, "GlobalFlags", global_flags),
    api!(Kernel32, "GlobalFree", global_free),
    api!(Kernel32, "LocalAlloc", local_alloc),
    api!(Kernel32, "LocalReAlloc", local_re_alloc),
    api!(Kernel32, "LocalLock", local_lock),
    api!(Kernel32, "LocalUnlock", local_unlock),
    api!(Kernel32, "LocalHandle", local_handle),
    api!(Kernel32, "LocalSize", local_size),
    api!(Kernel32, "LocalFlags", local_flags),
    api!(Kernel32, "LocalFree", local_free),
];

/// GMEM_MOVEABLE・LMEM_MOVEABLE
const MOVEABLE: u32 = 0x0002;
/// GMEM_ZEROINIT・LMEM_ZEROINIT
const ZEROINIT: u32 = 0x0040;
/// GMEM_MODIFY・LMEM_MODIFY
const MODIFY: u32 = 0x0080;
/// GMEM_DDESHARE
const DDESHARE: u32 = 0x2000;
/// GlobalFlags・LocalFlags の捨てた印 (GMEM_DISCARDED・LMEM_DISCARDED)。
const DISCARDED: u32 = 0x4000;
/// 鍵の数の上限 (項目の 8 ビット)。
const MAX_LOCKS: u8 = 0xFF;
/// ERROR_DISCARDED
const ERROR_DISCARDED: WinError = WinError::code::<157>();
/// ERROR_NOT_LOCKED
const ERROR_NOT_LOCKED: WinError = WinError::code::<158>();

/// どちらの組の関数か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// `Global*`
    Global,
    /// `Local*`
    Local,
}

impl Family {
    /// 捨てられる印の値 (GMEM_DISCARDABLE 0x100、LMEM_DISCARDABLE 0xF00)。
    ///
    /// # 契約
    /// - 後: 組の捨てられる印の値 @test(sake::guests globalmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn discardable(self) -> u32 {
        match self {
            Family::Global => 0x0100,
            Family::Local => 0x0F00,
        }
    }

    /// 組の扱う旗の全て (確保と伸縮)。
    ///
    /// # 契約
    /// - 後: 動かせる・0 で埋める・変えるだけ・捨てられる印と、Global なら DDE の共有の印 @test(sake::guests globalmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn known(self) -> u32 {
        let shared = match self {
            Family::Global => DDESHARE,
            Family::Local => 0,
        };
        MOVEABLE | ZEROINIT | MODIFY | self.discardable() | shared
    }

    /// 組の関数の名前。
    ///
    /// # 契約
    /// - 後: Global なら `global`、Local なら `local`
    const fn name(self, global: &'static str, local: &'static str) -> &'static str {
        match self {
            Family::Global => global,
            Family::Local => local,
        }
    }
}

/// 動かせるブロックの覚え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moveable {
    /// 中身のヒープのブロック。捨てたなら `None`。
    data: Option<u32>,
    /// 頼まれた大きさ (捨てたなら 0)。
    size: u32,
    /// 鍵の数 (上限 [`MAX_LOCKS`])。
    locks: u8,
    /// 捨てられる印。
    discardable: bool,
    /// DDE の共有の印。
    shared: bool,
}

impl Moveable {
    /// 項目の旗の語 (Windows 実機と同じ並び)。
    ///
    /// # 契約
    /// - 後: 使用中 1、動かせる 2、捨てられる 4、捨てた 8、DDE の共有 0x8000、ビット 16 から鍵の数 @test(sake::guests globalmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(Self) -> u32)]
    fn entry(self) -> u32 {
        let mut flags = 0x1 | 0x2 | u32::from(self.locks) << 16;
        if self.discardable {
            flags |= 0x4;
        }
        if self.data.is_none() {
            flags |= 0x8;
        }
        if self.shared {
            flags |= 0x8000;
        }
        flags
    }

    /// `GlobalFlags`・`LocalFlags` の答え。
    ///
    /// # 契約
    /// - 後: 鍵の数、捨てられる印 (組の値)、捨てた 0x4000、Global なら DDE の共有 0x2000 @test(sake::guests globalmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
    #[flux_rs::spec(fn(Self, Family) -> u32)]
    fn flags(self, family: Family) -> u32 {
        let mut flags = u32::from(self.locks);
        if self.discardable {
            flags |= family.discardable();
        }
        if self.data.is_none() {
            flags |= DISCARDED;
        }
        if self.shared && family == Family::Global {
            flags |= DDESHARE;
        }
        flags
    }
}

/// Global と Local のメモリの覚え: 動かせるブロック (手から) と、その中身の持ち主 (中身の先頭から手へ)。
#[derive(Debug, Default)]
pub(in crate::win) struct Globals {
    moveable: BTreeMap<u32, Moveable>,
    owners: BTreeMap<u32, u32>,
}

/// 手が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// 動かせるブロック。
    Moveable(Moveable),
    /// 固定のブロック (ヒープのブロック)。
    Fixed,
}

/// 手が指すもの。
///
/// # 契約
/// - 拒む: 動かせるブロックの手でも、固定のブロックでもない (NULL、動かせるブロックの中身の指し先を含む) なら `End`
/// - 後: 動かせるブロックの覚えか、固定のブロック @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Target, End>)]
fn target(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Target, End> {
    if let Some(found) = ctx.dll().globals.moveable.get(&handle) {
        return Ok(Target::Moveable(*found));
    }
    if ctx.dll().globals.owners.contains_key(&handle) {
        return Err(unsupported(api, Kernel32Case::MoveablePointerAsHandle));
    }
    if heap::size_of(ctx, handle).is_some() {
        return Ok(Target::Fixed);
    }
    Err(unsupported(api, Kernel32Case::NotGlobalBlock))
}

/// 動かせるブロックの覚えを変えて、項目へ書き写す。
///
/// # 契約
/// - 前: `handle` は動かせるブロックの手 @caller
/// - 拒む: 項目へ書けなければ `End` (項目はヒープのブロックなので内部の不変条件の違反)
/// - 後: 覚えを `block` にし、項目に旗の語と中身の指し先 (捨てたなら 0) を書く @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えを変えた後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Moveable) -> Result<(), End>)]
fn store(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32, block: Moveable) -> Result<(), End> {
    ctx.dll_mut().globals.moveable.insert(handle, block);
    let entry = handle.wrapping_sub(4);
    abi::write_u32(ctx.process(), ctx.env(), Va::new(entry), block.entry())
        .and_then(|()| abi::write_u32(ctx.process(), ctx.env(), Va::new(handle), block.data.unwrap_or(0)))
        .or_fault()?
        .map_err(|_| crate::win::state("動かせるブロックの項目へ書けない"))
}

/// `GlobalAlloc`・`LocalAlloc`。
///
/// # 契約
/// - 拒む: 組の扱わない旗、固定のブロックの捨てられる印か DDE の共有の印なら `End`
/// - 後: 固定なら `bytes` バイト (Global は 0 なら 1) のヒープのブロック、動かせるなら項目と中身 (0 バイトなら捨てたブロック) を置いた手。ZEROINIT なら中身は 0。取れなければ ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープを足すか項目を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Family, u32, u32) -> Result<Reply, End>)]
fn alloc(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, flags: u32, bytes: u32) -> Result<Reply, End> {
    let api = family.name("GlobalAlloc", "LocalAlloc");
    if flags & !(family.known() & !MODIFY) != 0 {
        return Err(unsupported(api, Kernel32Case::OtherAllocFlags));
    }
    let zeroed = flags & ZEROINIT != 0;
    if flags & MOVEABLE == 0 {
        if flags & (family.discardable() | DDESHARE) != 0 {
            return Err(unsupported(api, Kernel32Case::FixedBlockDiscardableOrDdeShare));
        }
        let size = match family {
            Family::Global => bytes.max(1),
            Family::Local => bytes,
        };
        return match heap::alloc_bytes(ctx, size, zeroed)? {
            Some(block) => Ok(Reply::Return(block)),
            None => ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0),
        };
    }
    let Some(entry) = heap::alloc_bytes(ctx, 8, false)? else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    };
    let data = if bytes == 0 {
        None
    } else if let Some(data) = heap::alloc_bytes(ctx, bytes, zeroed)? { Some(data) } else {
        heap::free_bytes(ctx, entry);
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    };
    let handle = entry.wrapping_add(4);
    if let Some(data) = data {
        ctx.dll_mut().globals.owners.insert(data, handle);
    }
    let block = Moveable { data, size: bytes, locks: 0, discardable: flags & family.discardable() != 0, shared: flags & DDESHARE != 0 };
    store(ctx, handle, block)?;
    Ok(Reply::Return(handle))
}

/// `GlobalReAlloc`・`LocalReAlloc`。
///
/// # 契約
/// - 拒む: [`target`] の拒む手、組の扱わない旗、固定のブロックを動かせるブロックにする MODIFY、固定のブロックを 0 バイトにする、動かせる印の無い 0 バイトへの伸縮なら `End`
/// - 後: MODIFY は動かせるブロックの捨てられる印だけを変えて手を返す (固定のブロックは何も変えない)。固定のブロックは伸縮した指し先 (MOVEABLE なら動かしてよい)。動かせるブロックは、0 バイトなら鍵が無ければ中身を捨て (鍵があれば最後のエラーを変えずに NULL)、捨てたブロックには新しい中身を置き、他は中身を伸縮して (鍵があれば MOVEABLE のときだけ動かしてよい) 手を返す。ZEROINIT なら伸びた所は 0。取れなければ ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 中身を写すか項目を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Family, u32, u32, u32) -> Result<Reply, End>)]
fn re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32, bytes: u32, flags: u32) -> Result<Reply, End> {
    let api = family.name("GlobalReAlloc", "LocalReAlloc");
    if flags & !family.known() != 0 {
        return Err(unsupported(api, Kernel32Case::OtherReallocFlags));
    }
    let zeroed = flags & ZEROINIT != 0;
    let may_move = flags & MOVEABLE != 0;
    match target(ctx, api, handle)? {
        Target::Fixed if flags & MODIFY != 0 => {
            if may_move {
                return Err(unsupported(api, Kernel32Case::ModifyFixedToMoveable));
            }
            Ok(Reply::Return(handle))
        }
        Target::Fixed => {
            if bytes == 0 {
                return Err(unsupported(api, Kernel32Case::ResizeFixedToZero));
            }
            match heap::resize_bytes(ctx, handle, bytes, zeroed, may_move)? {
                Some(block) => Ok(Reply::Return(block)),
                None => ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0),
            }
        }
        Target::Moveable(block) if flags & MODIFY != 0 => {
            store(ctx, handle, Moveable { discardable: flags & family.discardable() != 0, ..block })?;
            Ok(Reply::Return(handle))
        }
        Target::Moveable(block) if bytes == 0 => {
            if !may_move {
                return Err(unsupported(api, Kernel32Case::ResizeFixedToZeroWithoutMoveable));
            }
            if block.locks != 0 {
                // 最後のエラーは変えない (guest/globalmem.golden の moveable.discard_locked)。
                return Ok(Reply::Return(0));
            }
            if let Some(data) = block.data {
                ctx.dll_mut().globals.owners.remove(&data);
                heap::free_bytes(ctx, data);
            }
            store(ctx, handle, Moveable { data: None, size: 0, ..block })?;
            Ok(Reply::Return(handle))
        }
        Target::Moveable(block) => {
            let moved = match block.data {
                None => heap::alloc_bytes(ctx, bytes, zeroed)?,
                Some(data) => heap::resize_bytes(ctx, data, bytes, zeroed, may_move || block.locks == 0)?,
            };
            let Some(data) = moved else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
            if let Some(old) = block.data {
                ctx.dll_mut().globals.owners.remove(&old);
            }
            ctx.dll_mut().globals.owners.insert(data, handle);
            store(ctx, handle, Moveable { data: Some(data), size: bytes, ..block })?;
            Ok(Reply::Return(handle))
        }
    }
}

/// `GlobalLock`・`LocalLock`。
///
/// # 契約
/// - 拒む: NULL でなく [`target`] の拒む手なら `End`
/// - 後: NULL なら NULL。固定のブロックはその指し先。動かせるブロックは鍵を一つ足して (上限 255 で止まる) 中身の指し先、捨てたブロックは ERROR_DISCARDED で NULL @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Family, u32) -> Result<Reply, End>)]
fn lock(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    if handle == 0 {
        return Ok(Reply::Return(0));
    }
    match target(ctx, family.name("GlobalLock", "LocalLock"), handle)? {
        Target::Fixed => Ok(Reply::Return(handle)),
        Target::Moveable(Moveable { data: None, .. }) => ctx.fail(ERROR_DISCARDED, 0),
        Target::Moveable(block @ Moveable { data: Some(data), .. }) => {
            let locks = if block.locks == MAX_LOCKS { MAX_LOCKS } else { block.locks.saturating_add(1) };
            store(ctx, handle, Moveable { locks, ..block })?;
            Ok(Reply::Return(data))
        }
    }
}

/// `GlobalUnlock`・`LocalUnlock`。
///
/// # 契約
/// - 拒む: [`target`] の拒む手 (NULL を含む) なら `End`
/// - 後: 固定のブロックは Global なら TRUE、Local なら ERROR_NOT_LOCKED で FALSE。動かせるブロックは、鍵が無ければ ERROR_NOT_LOCKED で FALSE、鍵を一つ外して残れば TRUE、残らなければ最後のエラーを 0 にして FALSE @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Family, u32) -> Result<Reply, End>)]
fn unlock(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    match target(ctx, family.name("GlobalUnlock", "LocalUnlock"), handle)? {
        Target::Fixed => match family {
            Family::Global => Ok(Reply::Return(TRUE)),
            Family::Local => ctx.fail(ERROR_NOT_LOCKED, FALSE),
        },
        Target::Moveable(Moveable { locks: 0, .. }) => ctx.fail(ERROR_NOT_LOCKED, FALSE),
        Target::Moveable(block) => {
            let locks = block.locks.saturating_sub(1);
            store(ctx, handle, Moveable { locks, ..block })?;
            if locks == 0 { ctx.fail(WinError::SUCCESS, FALSE) } else { Ok(Reply::Return(TRUE)) }
        }
    }
}

/// `GlobalHandle`・`LocalHandle`。
///
/// # 契約
/// - 拒む: NULL でなく、動かせるブロックの中身・手でも固定のブロックでもなければ `End`
/// - 後: NULL は ERROR_INVALID_HANDLE で NULL。動かせるブロックの中身の指し先ならその手、手か固定のブロックならそのもの @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Family, u32) -> Result<Reply, End>)]
fn handle_of(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, pointer: u32) -> Result<Reply, End> {
    if pointer == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if let Some(handle) = ctx.dll().globals.owners.get(&pointer) {
        return Ok(Reply::Return(*handle));
    }
    match target(ctx, family.name("GlobalHandle", "LocalHandle"), pointer)? {
        Target::Fixed | Target::Moveable(_) => Ok(Reply::Return(pointer)),
    }
}

/// `GlobalSize`・`LocalSize`。
///
/// # 契約
/// - 拒む: [`target`] の拒む手 (NULL を含む) なら `End`
/// - 後: 固定のブロックはヒープの頼まれた大きさ、動かせるブロックは頼まれた大きさ (捨てたなら 0) @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, Family, u32) -> Result<Reply, End>)]
fn size(ctx: &Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    let api = family.name("GlobalSize", "LocalSize");
    match target(ctx, api, handle)? {
        Target::Fixed => Ok(Reply::Return(heap::size_of(ctx, handle).ok_or(crate::win::state("固定のブロックの大きさ"))?)),
        Target::Moveable(block) => Ok(Reply::Return(block.size)),
    }
}

/// `GlobalFlags`・`LocalFlags`。
///
/// # 契約
/// - 拒む: [`target`] の拒む手 (NULL を含む) なら `End`
/// - 後: 固定のブロックは 0、動かせるブロックは [`Moveable::flags`] @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, Family, u32) -> Result<Reply, End>)]
fn flags(ctx: &Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    match target(ctx, family.name("GlobalFlags", "LocalFlags"), handle)? {
        Target::Fixed => Ok(Reply::Return(0)),
        Target::Moveable(block) => Ok(Reply::Return(block.flags(family))),
    }
}

/// `GlobalFree`・`LocalFree`。
///
/// # 契約
/// - 拒む: NULL でなく [`target`] の拒む手なら `End`
/// - 後: NULL は何もせず NULL。固定のブロックは解放、動かせるブロックは鍵があっても中身と項目を解放して NULL @test(sake::guests globalmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Family, u32) -> Result<Reply, End>)]
fn free(ctx: &mut Ctx<'_, '_, Kernel32>, family: Family, handle: u32) -> Result<Reply, End> {
    if handle == 0 {
        return Ok(Reply::Return(0));
    }
    match target(ctx, family.name("GlobalFree", "LocalFree"), handle)? {
        Target::Fixed => {
            heap::free_bytes(ctx, handle);
        }
        Target::Moveable(block) => {
            ctx.dll_mut().globals.moveable.remove(&handle);
            if let Some(data) = block.data {
                ctx.dll_mut().globals.owners.remove(&data);
                heap::free_bytes(ctx, data);
            }
            heap::free_bytes(ctx, handle.wrapping_sub(4));
        }
    }
    Ok(Reply::Return(0))
}

/// 手の指すブロックの中身の場所と大きさ (クリップボードが読み書きする)。
///
/// # 契約
/// - 拒む: [`target`] の拒む手、捨てたブロックなら `End`
/// - 後: 固定のブロックか動かせるブロックの、中身の場所と頼まれた大きさ @test(sake::guests clipboard::the_default_host_matches_windows) @test(sake::guests webhost::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<(u32, u32), End>)]
pub(in crate::win) fn block_contents(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<(u32, u32), End> {
    let block = contents(ctx, api, handle)?;
    if block.at == 0 { Err(unsupported(api, Kernel32Case::DiscardedMoveableBlock)) } else { Ok((block.at, block.size)) }
}

/// 手が動かせるブロックか。
///
/// # 契約
/// - 拒む: [`target`] の拒む手なら `End`
/// - 後: 動かせるブロックなら真、固定のブロックなら偽 @test(sake::guests clipboard::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<bool, End>)]
pub(in crate::win) fn is_moveable(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<bool, End> {
    match target(ctx, api, handle)? {
        Target::Fixed => Ok(false),
        Target::Moveable(_) => Ok(true),
    }
}

/// `bytes` バイトの動かせるブロックを `GlobalAlloc(GMEM_MOVEABLE)` と同じく取る。
///
/// # 契約
/// - 拒む: ヒープを足す途中で止まれば `End`
/// - 後: 手と中身の場所。取れなければ `None` (最後のエラーは ERROR_NOT_ENOUGH_MEMORY) @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`alloc`] と同じ
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<(u32, u32)>, End>)]
pub(in crate::win) fn alloc_moveable(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, bytes: u32) -> Result<Option<(u32, u32)>, End> {
    match alloc(ctx, Family::Global, MOVEABLE, bytes)? {
        Reply::Return(0) => Ok(None),
        Reply::Return(handle) => block_contents(ctx, api, handle).map(|(at, _)| Some((handle, at))),
        Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_) => Err(crate::win::state("GlobalAlloc の答え")),
    }
}

/// 流れ (CreateStreamOnHGlobal) が読み書きするブロックの今の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Contents {
    /// 中身の場所。捨てたブロック (大きさ 0) なら 0。
    pub(in crate::win) at: u32,
    /// 頼まれた大きさ。
    pub(in crate::win) size: u32,
    /// GlobalLock と GlobalUnlock で挟むと最後のエラーが 0 になるか (鍵の無い動かせるブロックだけ)。
    pub(in crate::win) resets_error: bool,
}

/// 手 `handle` のブロックの今の中身 (GlobalLock で借りる場所と GlobalSize の大きさ)。
///
/// # 契約
/// - 拒む: [`target`] の拒む手なら `End`
/// - 後: 中身の場所と頼まれた大きさ (捨てたブロックは 0 と 0)、鍵を掛けて外すと最後のエラーを 0 にするか。鍵の数は変えない @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32) -> Result<Contents, End>)]
pub(in crate::win) fn contents(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Contents, End> {
    match target(ctx, api, handle)? {
        Target::Moveable(block) => Ok(Contents { at: block.data.unwrap_or(0), size: block.size, resets_error: block.locks == 0 }),
        Target::Fixed => {
            let size = heap::size_of(ctx, handle).ok_or(crate::win::state("固定のブロックの大きさ"))?;
            Ok(Contents { at: handle, size, resets_error: false })
        }
    }
}

/// 中身の無い動かせるブロック (CreateStreamOnHGlobal が NULL の代わりに作る `GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE, 0)`)。
///
/// # 契約
/// - 拒む: [`alloc`] の拒むものと、取れないときは `End`
/// - 後: 捨てた印の付いた、DDE の共有の印のブロックの手 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`alloc`] と同じ
///
/// 篩型で絞らない: 整数を受け取らず、返す手はどの値でも (載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str) -> Result<u32, End>)]
pub(in crate::win) fn alloc_empty(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<u32, End> {
    handle_in(api, alloc(ctx, Family::Global, MOVEABLE | DDESHARE, 0)?)
}

/// 手 `handle` のブロックを `bytes` バイトにする (`GlobalReAlloc(handle, bytes, GMEM_MOVEABLE | GMEM_ZEROINIT)`)。
///
/// # 契約
/// - 拒む: [`re_alloc`] の拒むものと、取れないとき (Windows で測っていない) は `End`
/// - 後: 伸縮した後の手。伸びた所は 0 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`re_alloc`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32) -> Result<u32, End>)]
pub(in crate::win) fn resize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, bytes: u32) -> Result<u32, End> {
    target(ctx, api, handle)?;
    handle_in(api, re_alloc(ctx, Family::Global, handle, bytes, MOVEABLE | ZEROINIT)?)
}

/// 確保と伸縮の答えの手。
///
/// # 契約
/// - 拒む: NULL の答えは `End` (流れのブロックが取れないときの Windows の答えは測っていない)
/// - 後: 答えの手
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 手はどの値でも (NULL だけを拒む)
#[flux_rs::spec(fn(&str, Reply) -> Result<u32, End>)]
fn handle_in(api: &'static str, reply: Reply) -> Result<u32, End> {
    match reply {
        Reply::Return(0) => Err(unsupported(api, Kernel32Case::StreamBlockUnavailable)),
        Reply::Return(handle) => Ok(handle),
        Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_) => {
            Err(crate::win::state("ブロックの確保が手でない答えを返した"))
        }
    }
}

/// `GlobalLock` と同じに固定して中身の場所を答える (gdi32 の CreateDIBPatternBrush)。
///
/// # 契約
/// - 拒む: [`lock`] と同じ
/// - 後: [`lock`] (Global の組) の返す場所 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`lock`] と同じ
///
/// 篩型で絞らない: ハンドルはどの値でも ([`target`] が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<u32, End>)]
pub(in crate::win) fn locked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32) -> Result<u32, End> {
    let Reply::Return(at) = lock(ctx, Family::Global, handle)? else { return Err(crate::win::state("GlobalLock の答え")) };
    Ok(at)
}

/// `GlobalUnlock` と同じに放す (gdi32 の CreateDIBPatternBrush)。
///
/// # 契約
/// - 拒む: [`unlock`] と同じ
/// - 後: [`unlock`] (Global の組) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`unlock`] と同じ
///
/// 篩型で絞らない: ハンドルはどの値でも ([`target`] が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<(), End>)]
pub(in crate::win) fn unlocked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32) -> Result<(), End> {
    unlock(ctx, Family::Global, handle).map(|_| ())
}

/// ブロックを `GlobalFree` と同じく解放する (流れの Release の fDeleteOnRelease)。
///
/// # 契約
/// - 拒む: [`target`] の拒む手なら `End`
/// - 後: [`free`] と同じに解放する。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<(), End>)]
pub(in crate::win) fn free_block(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<(), End> {
    target(ctx, api, handle)?;
    free(ctx, Family::Global, handle).map(|_| ())
}

/// # 契約
/// - 拒む: [`alloc`] と同じ
/// - 後: [`alloc`] (Global の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`alloc`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn global_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, bytes): (u32, u32)) -> Result<Reply, End> {
    alloc(ctx, Family::Global, flags, bytes)
}

/// # 契約
/// - 拒む: [`alloc`] と同じ
/// - 後: [`alloc`] (Local の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`alloc`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn local_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, bytes): (u32, u32)) -> Result<Reply, End> {
    alloc(ctx, Family::Local, flags, bytes)
}

/// # 契約
/// - 拒む: [`re_alloc`] と同じ
/// - 後: [`re_alloc`] (Global の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`re_alloc`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn global_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, bytes, flags): (u32, u32, u32)) -> Result<Reply, End> {
    re_alloc(ctx, Family::Global, handle, bytes, flags)
}

/// # 契約
/// - 拒む: [`re_alloc`] と同じ
/// - 後: [`re_alloc`] (Local の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`re_alloc`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn local_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, bytes, flags): (u32, u32, u32)) -> Result<Reply, End> {
    re_alloc(ctx, Family::Local, handle, bytes, flags)
}

/// # 契約
/// - 拒む: [`lock`] と同じ
/// - 後: [`lock`] (Global の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`lock`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_lock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    lock(ctx, Family::Global, handle)
}

/// # 契約
/// - 拒む: [`lock`] と同じ
/// - 後: [`lock`] (Local の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`lock`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn local_lock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    lock(ctx, Family::Local, handle)
}

/// # 契約
/// - 拒む: [`unlock`] と同じ
/// - 後: [`unlock`] (Global の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`unlock`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_unlock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    unlock(ctx, Family::Global, handle)
}

/// # 契約
/// - 拒む: [`unlock`] と同じ
/// - 後: [`unlock`] (Local の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`unlock`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn local_unlock(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    unlock(ctx, Family::Local, handle)
}

/// # 契約
/// - 拒む: [`handle_of`] と同じ
/// - 後: [`handle_of`] (Global の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`handle_of`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (pointer,): (u32,)) -> Result<Reply, End> {
    handle_of(ctx, Family::Global, pointer)
}

/// # 契約
/// - 拒む: [`handle_of`] と同じ
/// - 後: [`handle_of`] (Local の組)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`handle_of`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn local_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (pointer,): (u32,)) -> Result<Reply, End> {
    handle_of(ctx, Family::Local, pointer)
}

/// # 契約
/// - 拒む: [`size`] と同じ
/// - 後: [`size`] (Global の組)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_size(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    size(ctx, Family::Global, handle)
}

/// # 契約
/// - 拒む: [`size`] と同じ
/// - 後: [`size`] (Local の組)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn local_size(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    size(ctx, Family::Local, handle)
}

/// # 契約
/// - 拒む: [`flags`] と同じ
/// - 後: [`flags`] (Global の組)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_flags(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    flags(ctx, Family::Global, handle)
}

/// # 契約
/// - 拒む: [`flags`] と同じ
/// - 後: [`flags`] (Local の組)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn local_flags(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    flags(ctx, Family::Local, handle)
}

/// # 契約
/// - 拒む: [`free`] と同じ
/// - 後: [`free`] (Global の組)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn global_free(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    free(ctx, Family::Global, handle)
}

/// # 契約
/// - 拒む: [`free`] と同じ
/// - 後: [`free`] (Local の組)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn local_free(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    free(ctx, Family::Local, handle)
}
