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

use std::collections::BTreeMap;

use super::api::{Api, At, FALSE, TRUE, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows, heap};
use crate::end::End;
use crate::guest::Va;

/// Global と Local のメモリの関数。
pub static APIS: [Api; 16] = [
    api!("kernel32", "GlobalAlloc", global_alloc, 2),
    api!("kernel32", "GlobalReAlloc", global_re_alloc, 3),
    api!("kernel32", "GlobalLock", global_lock, 1),
    api!("kernel32", "GlobalUnlock", global_unlock, 1),
    api!("kernel32", "GlobalHandle", global_handle, 1),
    api!("kernel32", "GlobalSize", global_size, 1),
    api!("kernel32", "GlobalFlags", global_flags, 1),
    api!("kernel32", "GlobalFree", global_free, 1),
    api!("kernel32", "LocalAlloc", local_alloc, 2),
    api!("kernel32", "LocalReAlloc", local_re_alloc, 3),
    api!("kernel32", "LocalLock", local_lock, 1),
    api!("kernel32", "LocalUnlock", local_unlock, 1),
    api!("kernel32", "LocalHandle", local_handle, 1),
    api!("kernel32", "LocalSize", local_size, 1),
    api!("kernel32", "LocalFlags", local_flags, 1),
    api!("kernel32", "LocalFree", local_free, 1),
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
const ERROR_DISCARDED: WinError = WinError(157);
/// ERROR_NOT_LOCKED
const ERROR_NOT_LOCKED: WinError = WinError(158);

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
    /// - 前: なし
    /// - 後: 組の捨てられる印の値 @test(sake::globalmem globalmem::the_default_host_matches_windows)
    const fn discardable(self) -> u32 {
        match self {
            Family::Global => 0x0100,
            Family::Local => 0x0F00,
        }
    }

    /// 組の扱う旗の全て (確保と伸縮)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 動かせる・0 で埋める・変えるだけ・捨てられる印と、Global なら DDE の共有の印 @test(sake::globalmem globalmem::the_default_host_matches_windows)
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
    /// - 前: なし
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
    /// - 前: なし
    /// - 後: 使用中 1、動かせる 2、捨てられる 4、捨てた 8、DDE の共有 0x8000、ビット 16 から鍵の数 @test(sake::globalmem globalmem::the_default_host_matches_windows)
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
    /// - 前: なし
    /// - 後: 鍵の数、捨てられる印 (組の値)、捨てた 0x4000、Global なら DDE の共有 0x2000 @test(sake::globalmem globalmem::the_default_host_matches_windows)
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
pub(super) struct Globals {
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
/// - 前: なし
/// - 拒む: なし
/// - 後: 動かせるブロックの覚えか、固定のブロック。どちらでもなければ `None` @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn target(win: &Windows, handle: u32) -> Option<Target> {
    if let Some(found) = win.globals.moveable.get(&handle) {
        return Some(Target::Moveable(*found));
    }
    // 実機は動かせるブロックの中身の指し先を固定のブロックとして扱う — 中身はヒープの
    // ブロックなので、大きさの検索に落ちれば固定の意味になる (membad プローブの gsize.interior)。
    if heap::size_of(win, handle).is_some() {
        return Some(Target::Fixed);
    }
    None
}

/// 動かせるブロックの覚えを変えて、項目へ書き写す。
///
/// # 契約
/// - 前: `handle` は動かせるブロックの手 @caller
/// - 拒む: 項目へ書けなければ `End` (項目はヒープのブロックなので内部の不変条件の違反)
/// - 後: 覚えを `block` にし、項目に旗の語と中身の指し先 (捨てたなら 0) を書く @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env, win.globals
/// - 失敗: 変えうる env — 覚えを変えた後で書く途中で止まる
fn store(win: &mut Windows, env: &mut Env<'_>, handle: u32, block: Moveable) -> Result<(), End> {
    win.globals.moveable.insert(handle, block);
    let entry = handle.wrapping_sub(4);
    env.mem(win.process, |mem| {
        mem.write_u32(Va::new(entry), block.entry())?;
        mem.write_u32(Va::new(handle), block.data.unwrap_or(0))
    })?
    .map_err(|_| super::state("動かせるブロックの項目へ書けない"))
}

/// `GlobalAlloc`・`LocalAlloc`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 組の扱わない旗、固定のブロックの捨てられる印か DDE の共有の印なら `End`
/// - 後: 固定なら `bytes` バイト (Global は 0 なら 1) のヒープのブロック、動かせるなら項目と中身 (0 バイトなら捨てたブロック) を置いた手。ZEROINIT なら中身は 0。取れなければ ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations, win.globals
/// - 失敗: 変えうる env, win.heaps, win.allocations, win.globals — ヒープを足すか項目を書く途中で止まる
fn alloc(win: &mut Windows, env: &mut Env<'_>, at: At, family: Family, flags: u32, bytes: u32) -> Result<Reply, End> {
    let api = family.name("GlobalAlloc", "LocalAlloc");
    if flags & !(family.known() & !MODIFY) != 0 {
        return Err(unsupported(api, "動かせる・0 で埋める・捨てられる・DDE の共有の印 以外の旗"));
    }
    let zeroed = flags & ZEROINIT != 0;
    if flags & MOVEABLE == 0 {
        if flags & (family.discardable() | DDESHARE) != 0 {
            return Err(unsupported(api, "固定のブロックの捨てられる印か DDE の共有の印"));
        }
        let size = match family {
            Family::Global => bytes.max(1),
            Family::Local => bytes,
        };
        return match heap::alloc_bytes(win, env, size, zeroed)? {
            Some(block) => Ok(Reply::Return(block)),
            None => win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
        };
    }
    let Some(entry) = heap::alloc_bytes(win, env, 8, false)? else {
        return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0);
    };
    let data = if bytes == 0 {
        None
    } else {
        match heap::alloc_bytes(win, env, bytes, zeroed)? {
            Some(data) => Some(data),
            None => {
                heap::free_bytes(win, entry);
                return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0);
            }
        }
    };
    let handle = entry.wrapping_add(4);
    if let Some(data) = data {
        win.globals.owners.insert(data, handle);
    }
    let block = Moveable { data, size: bytes, locks: 0, discardable: flags & family.discardable() != 0, shared: flags & DDESHARE != 0 };
    store(win, env, handle, block)?;
    Ok(Reply::Return(handle))
}

/// `GlobalReAlloc`・`LocalReAlloc`。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`target`] の拒む手、組の扱わない旗、固定のブロックを動かせるブロックにする MODIFY、固定のブロックを 0 バイトにする、動かせる印の無い 0 バイトへの伸縮なら `End`
/// - 後: MODIFY は動かせるブロックの捨てられる印だけを変えて手を返す (固定のブロックは何も変えない)。固定のブロックは伸縮した指し先 (MOVEABLE なら動かしてよい)。動かせるブロックは、0 バイトなら鍵が無ければ中身を捨て (鍵があれば最後のエラーを変えずに NULL)、捨てたブロックには新しい中身を置き、他は中身を伸縮して (鍵があれば MOVEABLE のときだけ動かしてよい) 手を返す。ZEROINIT なら伸びた所は 0。取れなければ ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations, win.globals
/// - 失敗: 変えうる env, win.heaps, win.allocations, win.globals — 中身を写すか項目を書く途中で止まる
fn re_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, family: Family, handle: u32, bytes: u32, flags: u32) -> Result<Reply, End> {
    let api = family.name("GlobalReAlloc", "LocalReAlloc");
    if flags & !family.known() != 0 {
        return Err(unsupported(api, "動かせる・0 で埋める・変えるだけ・捨てられる・DDE の共有の印 以外の旗"));
    }
    let zeroed = flags & ZEROINIT != 0;
    let may_move = flags & MOVEABLE != 0;
    let Some(found) = target(win, handle) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    match found {
        Target::Fixed if flags & MODIFY != 0 => {
            if may_move {
                return Err(unsupported(api, "固定のブロックを動かせるブロックにする MODIFY"));
            }
            Ok(Reply::Return(handle))
        }
        Target::Fixed => {
            if bytes == 0 {
                return Err(unsupported(api, "固定のブロックを 0 バイトにする"));
            }
            match heap::resize_bytes(win, env, handle, bytes, zeroed, may_move)? {
                Some(block) => Ok(Reply::Return(block)),
                None => win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
            }
        }
        Target::Moveable(block) if flags & MODIFY != 0 => {
            store(win, env, handle, Moveable { discardable: flags & family.discardable() != 0, ..block })?;
            Ok(Reply::Return(handle))
        }
        Target::Moveable(block) if bytes == 0 => {
            if !may_move {
                return Err(unsupported(api, "動かせる印の無い 0 バイトへの伸縮"));
            }
            if block.locks != 0 {
                // 最後のエラーは変えない (guest/globalmem.golden の moveable.discard_locked)。
                return Ok(Reply::Return(0));
            }
            if let Some(data) = block.data {
                win.globals.owners.remove(&data);
                heap::free_bytes(win, data);
            }
            store(win, env, handle, Moveable { data: None, size: 0, ..block })?;
            Ok(Reply::Return(handle))
        }
        Target::Moveable(block) => {
            let moved = match block.data {
                None => heap::alloc_bytes(win, env, bytes, zeroed)?,
                Some(data) => heap::resize_bytes(win, env, data, bytes, zeroed, may_move || block.locks == 0)?,
            };
            let Some(data) = moved else { return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0) };
            if let Some(old) = block.data {
                win.globals.owners.remove(&old);
            }
            win.globals.owners.insert(data, handle);
            store(win, env, handle, Moveable { data: Some(data), size: bytes, ..block })?;
            Ok(Reply::Return(handle))
        }
    }
}

/// 動かせる経路の印。実機は手の第 2 ビットで固定と動かせるを分ける: ビットの立たない手は
/// 検証なしでそのまま指し先として返り、ビットの立つ手は動かせるブロックの表を引く
/// (glocksweep プローブで測定 — 1,2,3,8-11,16-… は成功し 4-7,12-15,20-… は ERROR_INVALID_HANDLE)。
/// 動かせるブロックの項目は 8 揃えのヒープのブロックの +4 なので、手には必ずこのビットが立つ。
const MOVEABLE_HANDLE_BIT: u32 = 0x4;

/// `GlobalLock`・`LocalLock`。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でなく [`target`] の拒む手なら `End`
/// - 後: NULL なら NULL。固定のブロックはその指し先。動かせるブロックは鍵を一つ足して (上限 255 で止まる) 中身の指し先、捨てたブロックは ERROR_DISCARDED で NULL @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env, win.globals
/// - 失敗: 変えうる env, win.globals — 項目を書く途中で止まる
fn lock(win: &mut Windows, env: &mut Env<'_>, at: At, _family: Family, handle: u32) -> Result<Reply, End> {
    if handle == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は第 2 ビットの立たない手を検証なしで固定のブロックとしてそのまま返す
    // (membad プローブの glock.wild — 手 1 が 1 のまま返る)。ビットの立つ手は動かせる
    // ブロックの表を引き、載っていなければ ERROR_INVALID_HANDLE で NULL (glock.brush)。
    if handle & MOVEABLE_HANDLE_BIT == 0 {
        return Ok(Reply::Return(handle));
    }
    let Some(found) = target(win, handle) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    match found {
        Target::Fixed => Ok(Reply::Return(handle)),
        Target::Moveable(Moveable { data: None, .. }) => win.fail(env, at.thread, ERROR_DISCARDED, 0),
        Target::Moveable(block @ Moveable { data: Some(data), .. }) => {
            let locks = if block.locks == MAX_LOCKS { MAX_LOCKS } else { block.locks.saturating_add(1) };
            store(win, env, handle, Moveable { locks, ..block })?;
            Ok(Reply::Return(data))
        }
    }
}

/// `GlobalUnlock`・`LocalUnlock`。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`target`] の拒む手 (NULL を含む) なら `End`
/// - 後: 固定のブロックは Global なら TRUE、Local なら ERROR_NOT_LOCKED で FALSE。動かせるブロックは、鍵が無ければ ERROR_NOT_LOCKED で FALSE、鍵を一つ外して残れば TRUE、残らなければ最後のエラーを 0 にして FALSE @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env, win.globals
/// - 失敗: 変えうる env, win.globals — 項目か最後のエラーを書く途中で止まる
fn unlock(win: &mut Windows, env: &mut Env<'_>, at: At, family: Family, handle: u32) -> Result<Reply, End> {
    // 実機は第 2 ビットの立たない手を検証なしで固定のブロックとして扱う (glocksweep・gnull
    // プローブで測定): Global は最後のエラーを変えずに TRUE、Local は ERROR_NOT_LOCKED で FALSE。
    // ビットの立つ載っていない手は ERROR_INVALID_HANDLE としながら Global なら TRUE、
    // Local なら FALSE を返す (membad プローブの gunlock.brush)。
    if handle & MOVEABLE_HANDLE_BIT == 0 {
        return match family {
            Family::Global => Ok(Reply::Return(TRUE)),
            Family::Local => win.fail(env, at.thread, ERROR_NOT_LOCKED, FALSE),
        };
    }
    let Some(found) = target(win, handle) else {
        let value = match family {
            Family::Global => TRUE,
            Family::Local => FALSE,
        };
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, value);
    };
    match found {
        Target::Fixed => match family {
            Family::Global => Ok(Reply::Return(TRUE)),
            Family::Local => win.fail(env, at.thread, ERROR_NOT_LOCKED, FALSE),
        },
        Target::Moveable(Moveable { locks: 0, .. }) => win.fail(env, at.thread, ERROR_NOT_LOCKED, FALSE),
        Target::Moveable(block) => {
            let locks = block.locks.saturating_sub(1);
            store(win, env, handle, Moveable { locks, ..block })?;
            if locks == 0 { win.fail(env, at.thread, WinError::SUCCESS, FALSE) } else { Ok(Reply::Return(TRUE)) }
        }
    }
}

/// `GlobalHandle`・`LocalHandle`。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でなく、動かせるブロックの中身・手でも固定のブロックでもなければ `End`
/// - 後: NULL は ERROR_INVALID_HANDLE で NULL。動かせるブロックの中身の指し先ならその手、手か固定のブロックならそのもの @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn handle_of(win: &mut Windows, env: &mut Env<'_>, at: At, _family: Family, pointer: u32) -> Result<Reply, End> {
    if pointer == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if let Some(handle) = win.globals.owners.get(&pointer) {
        return Ok(Reply::Return(*handle));
    }
    let Some(found) = target(win, pointer) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    match found {
        Target::Fixed | Target::Moveable(_) => Ok(Reply::Return(pointer)),
    }
}

/// `GlobalSize`・`LocalSize`。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`target`] の拒む手 (NULL を含む) なら `End`
/// - 後: 固定のブロックはヒープの頼まれた大きさ、動かせるブロックは頼まれた大きさ (捨てたなら 0)。ブロックでない手は ERROR_INVALID_HANDLE で 0 @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn size(win: &Windows, env: &mut Env<'_>, at: At, _family: Family, handle: u32) -> Result<Reply, End> {
    // 実機はブロックでない手を ERROR_INVALID_HANDLE で 0 とする (membad プローブの gsize.brush)。
    let Some(found) = target(win, handle) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    match found {
        Target::Fixed => Ok(Reply::Return(heap::size_of(win, handle).ok_or(super::state("固定のブロックの大きさ"))?)),
        Target::Moveable(block) => Ok(Reply::Return(block.size)),
    }
}

/// `GlobalFlags`・`LocalFlags`。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`target`] の拒む手 (NULL を含む) なら `End`
/// - 後: 固定のブロックは 0、動かせるブロックは [`Moveable::flags`]。ブロックでない手は ERROR_INVALID_HANDLE で 0 @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn flags(win: &Windows, env: &mut Env<'_>, at: At, family: Family, handle: u32) -> Result<Reply, End> {
    let Some(found) = target(win, handle) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    match found {
        Target::Fixed => Ok(Reply::Return(0)),
        Target::Moveable(block) => Ok(Reply::Return(block.flags(family))),
    }
}

/// `GlobalFree`・`LocalFree`。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でなく [`target`] の拒む手なら `End`
/// - 後: NULL は何もせず NULL。固定のブロックは解放、動かせるブロックは鍵があっても中身と項目を解放して NULL。ブロックでない手は ERROR_INVALID_HANDLE @test(sake::globalmem globalmem::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.globals
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn free(win: &mut Windows, env: &mut Env<'_>, at: At, _family: Family, handle: u32) -> Result<Reply, End> {
    if handle == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(found) = target(win, handle) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    match found {
        Target::Fixed => {
            heap::free_bytes(win, handle);
        }
        Target::Moveable(block) => {
            win.globals.moveable.remove(&handle);
            if let Some(data) = block.data {
                win.globals.owners.remove(&data);
                heap::free_bytes(win, data);
            }
            heap::free_bytes(win, handle.wrapping_sub(4));
        }
    }
    Ok(Reply::Return(0))
}

/// 動かせるブロックの中身の場所と頼まれた大きさ (CreateStreamOnHGlobal の流れが読む)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 動かせるブロックでない手 (固定のブロックを含む)、捨てたブロックなら `End` (Windows で測っていない)
/// - 後: 中身のヒープのブロックの場所と頼まれた大きさ @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn moveable_contents(win: &Windows, api: &'static str, handle: u32) -> Result<(u32, u32), End> {
    match target(win, handle) {
        Some(Target::Moveable(Moveable { data: Some(data), size, .. })) => Ok((data, size)),
        Some(Target::Moveable(Moveable { data: None, .. })) => Err(unsupported(api, "捨てた動かせるブロック")),
        Some(Target::Fixed) => Err(unsupported(api, "固定のブロック")),
        None => Err(unsupported(api, "Global・Local のブロックでない手")),
    }
}

/// 動かせるブロックを `GlobalFree` と同じく解放する (流れの Release の fDeleteOnRelease)。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`target`] の拒む手なら `End`
/// - 後: [`free`] と同じに解放する。最後のエラーは変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.globals
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
pub(super) fn free_moveable(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, handle: u32) -> Result<(), End> {
    if target(win, handle).is_none() {
        return Err(unsupported(api, "Global・Local のブロックでない手"));
    }
    free(win, env, at, Family::Global, handle).map(|_| ())
}

/// # 契約
/// - 前: なし
/// - 拒む: [`alloc`] と同じ
/// - 後: [`alloc`] (Global の組)
/// - 変える: env, win.heaps, win.allocations, win.globals
/// - 失敗: 変えうる env, win.heaps, win.allocations, win.globals — [`alloc`] と同じ
fn global_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [flags, bytes]: [u32; 2]) -> Result<Reply, End> {
    alloc(win, env, at, Family::Global, flags, bytes)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`alloc`] と同じ
/// - 後: [`alloc`] (Local の組)
/// - 変える: env, win.heaps, win.allocations, win.globals
/// - 失敗: 変えうる env, win.heaps, win.allocations, win.globals — [`alloc`] と同じ
fn local_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [flags, bytes]: [u32; 2]) -> Result<Reply, End> {
    alloc(win, env, at, Family::Local, flags, bytes)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`re_alloc`] と同じ
/// - 後: [`re_alloc`] (Global の組)
/// - 変える: env, win.heaps, win.allocations, win.globals
/// - 失敗: 変えうる env, win.heaps, win.allocations, win.globals — [`re_alloc`] と同じ
fn global_re_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, bytes, flags]: [u32; 3]) -> Result<Reply, End> {
    re_alloc(win, env, at, Family::Global, handle, bytes, flags)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`re_alloc`] と同じ
/// - 後: [`re_alloc`] (Local の組)
/// - 変える: env, win.heaps, win.allocations, win.globals
/// - 失敗: 変えうる env, win.heaps, win.allocations, win.globals — [`re_alloc`] と同じ
fn local_re_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, bytes, flags]: [u32; 3]) -> Result<Reply, End> {
    re_alloc(win, env, at, Family::Local, handle, bytes, flags)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`lock`] と同じ
/// - 後: [`lock`] (Global の組)
/// - 変える: env, win.globals
/// - 失敗: 変えうる env, win.globals — [`lock`] と同じ
fn global_lock(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    lock(win, env, at, Family::Global, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`lock`] と同じ
/// - 後: [`lock`] (Local の組)
/// - 変える: env, win.globals
/// - 失敗: 変えうる env, win.globals — [`lock`] と同じ
fn local_lock(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    lock(win, env, at, Family::Local, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`unlock`] と同じ
/// - 後: [`unlock`] (Global の組)
/// - 変える: env, win.globals
/// - 失敗: 変えうる env, win.globals — [`unlock`] と同じ
fn global_unlock(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    unlock(win, env, at, Family::Global, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`unlock`] と同じ
/// - 後: [`unlock`] (Local の組)
/// - 変える: env, win.globals
/// - 失敗: 変えうる env, win.globals — [`unlock`] と同じ
fn local_unlock(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    unlock(win, env, at, Family::Local, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`handle_of`] と同じ
/// - 後: [`handle_of`] (Global の組)
/// - 変える: env
/// - 失敗: 変えうる env — [`handle_of`] と同じ
fn global_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [pointer]: [u32; 1]) -> Result<Reply, End> {
    handle_of(win, env, at, Family::Global, pointer)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`handle_of`] と同じ
/// - 後: [`handle_of`] (Local の組)
/// - 変える: env
/// - 失敗: 変えうる env — [`handle_of`] と同じ
fn local_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [pointer]: [u32; 1]) -> Result<Reply, End> {
    handle_of(win, env, at, Family::Local, pointer)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`size`] と同じ
/// - 後: [`size`] (Global の組)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn global_size(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    size(win, env, at, Family::Global, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`size`] と同じ
/// - 後: [`size`] (Local の組)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn local_size(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    size(win, env, at, Family::Local, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`flags`] と同じ
/// - 後: [`flags`] (Global の組)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn global_flags(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    flags(win, env, at, Family::Global, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`flags`] と同じ
/// - 後: [`flags`] (Local の組)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn local_flags(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    flags(win, env, at, Family::Local, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`free`] と同じ
/// - 後: [`free`] (Global の組)
/// - 変える: env, win.heaps, win.globals
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn global_free(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    free(win, env, at, Family::Global, handle)
}

/// # 契約
/// - 前: なし
/// - 拒む: [`free`] と同じ
/// - 後: [`free`] (Local の組)
/// - 変える: env, win.heaps, win.globals
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn local_free(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    free(win, env, at, Family::Local, handle)
}
