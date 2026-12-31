//! 文字列の写し (`SHStrDupA`・`SHStrDupW`) と、プロセスの間で渡すブロック (序数 7 から 10 の `SHAllocShared`・`SHLockShared`・
//! `SHUnlockShared`・`SHFreeShared`)。
//!
//! Windows 実機 (guest/shlmisc.golden・shlmisc.ja-golden) で測った決まり:
//! - SHStrDup は CoTaskMemAlloc のブロックに終わりの 0 までの写しを作って S_OK。NULL の文字列は出力先に NULL を書いて
//!   E_INVALIDARG。A は既定の ANSI コードページから変換する (変換できない列は MultiByteToWideChar の置き換えの文字)。
//! - 自分のプロセスの SHAllocShared のブロックは 8 バイトの境の、頼まれた大きさの写し (元が NULL なら 0)。何度 SHLockShared しても
//!   同じ番地。SHUnlockShared と SHFreeShared は 1。
//! - プロセス 0 の SHAllocShared はハンドルを返して最後のエラーを 0 にし、SHLockShared は NULL、SHFreeShared は 1 で何もしない。
//!   NULL のハンドルの SHLockShared は NULL、SHFreeShared は 1。
//! - 他は最後のエラーを変えない。

use sake_winapi::encoding::Encoding;
use core::marker::PhantomData;

use sake_kernel32_core::codepage::{cp932::Invalid, widen};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{DataLength, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use crate::cases::ShlwapiCase;
use crate::heap::Heap;
use crate::view::Texts;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// TRUE。
const TRUE: u32 = 1;
/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// ブロックの頭の大きさ (ハンドルは頭の番地、渡す番地はその後ろ)。
const HEAD: u32 = 8;

/// ハンドルと持ち主の表を持つ処理が借りるもの。
pub struct Sharing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// SHAllocShared のハンドルと、ブロックの持ち主。
    pub blocks: &'a mut BTreeMap<u32, Owner>,
    /// 呼んだプロセスの番号。
    pub pid: u32,
}

/// ブロックの持ち主のプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Owner {
    /// 自分のプロセス。
    Here,
    /// プロセス 0 (無いプロセス)。
    Nowhere,
}

/// 番号 `process` のプロセスが、自分のプロセス `own` から見て誰か。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセスは `None` (測っていない)
/// - 後: 0 は `Nowhere`、自分は `Here` @kani(shared_owners) @test(sake-shlwapi-core::blocks::calls tests::only_this_process_and_none_are_answered)
const fn owner_of(process: u32, own: u32) -> Option<Owner> {
    if process == 0 {
        Some(Owner::Nowhere)
    } else if process == own {
        Some(Owner::Here)
    } else {
        None
    }
}

/// 持ち主が `kept` (知らないハンドルは `None`) のハンドル `shared` への、プロセス `asked` からの SHLockShared の答えの番地。
///
/// # 契約
/// - 拒む: 知らないハンドルと、プロセス 0 のブロックの自分からの問い (測っていない) は `None`
/// - 後: NULL のハンドルとプロセス 0 からの問いは 0、自分のブロックは頭の後ろ @kani(shared_locks) @test(sake::guests shlmisc::the_default_host_matches_windows)
const fn locked(shared: u32, kept: Option<Owner>, asked: Owner) -> Option<u32> {
    if shared == 0 {
        return Some(0);
    }
    match (kept, asked) {
        (Some(Owner::Here | Owner::Nowhere), Owner::Nowhere) => Some(0),
        (Some(Owner::Here), Owner::Here) => Some(shared.wrapping_add(HEAD)),
        (Some(Owner::Nowhere), Owner::Here) | (None, Owner::Here | Owner::Nowhere) => None,
    }
}

/// 持ち主が `kept` のハンドル `shared` の、プロセス `asked` からの SHFreeShared がブロックを返すか。
///
/// # 契約
/// - 拒む: 知らないハンドルと、プロセス 0 のブロックの自分からの解放 (測っていない) は `None`
/// - 後: NULL のハンドルとプロセス 0 からの解放は偽 (何もしない)、自分のブロックは真 @kani(shared_locks) @test(sake::guests shlmisc::the_default_host_matches_windows)
const fn freed(shared: u32, kept: Option<Owner>, asked: Owner) -> Option<bool> {
    match locked(shared, kept, asked) {
        None => None,
        Some(place) => Some(place != 0),
    }
}

/// 測っていない大きさ。
fn too_large() -> Halt {
    Halt::Refused(ShlwapiCase::OutOfHeap.into())
}

/// 読めない文字列。
fn unreadable() -> Halt {
    Halt::Refused(ShlwapiCase::UnreadableText.into())
}

/// 文字列の写しの一つ。
pub trait Copied {
    /// 引数の文字列の族。
    const FAMILY: Encoding;
}

/// `SHStrDupA`。
pub struct Narrow;
/// `SHStrDupW`。
pub struct Wide;

impl Copied for Narrow {
    const FAMILY: Encoding = Encoding::Ansi;
}

impl Copied for Wide {
    const FAMILY: Encoding = Encoding::Wide;
}

/// 写しのブロックを待つ間に覚えること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Writing {
    /// 番地を書く出力先。
    pub out: u32,
    /// 出力先が 8 バイトの番地を持つか。
    pub wide: bool,
    /// 終わりの 0 を含まない単位の列。
    pub units: Vec<u16>,
}

/// `SHStrDup(文字列, 出力先)`。
///
/// # 契約
/// - 拒む: 読めない文字列と確保できない大きさは `Refused`。書けない出力先はアクセス違反
/// - 後: NULL の文字列は出力先に NULL を書いて E_INVALIDARG。他は CoTaskMemAlloc のブロックに終わりの 0 までの写しを作り、番地を出力先に書いて S_OK。最後のエラーは変えない @test(sake-shlwapi-core::blocks::calls tests::the_copy_ends_with_a_zero) @test(sake::guests shlmisc::the_default_host_matches_windows) @test(sake::guests japan::shlmisc::the_japanese_host_matches_windows)
/// - 失敗: ブロックを取った後で止まりうる
pub struct StrDup<F>(PhantomData<F>);

impl<F: Copied> Operation for StrDup<F> {
    type Args = (Va, WordOut);
    type State<'a> = Texts<'a>;
    type Ask = Heap;
    type Next = Writing;

    fn start(mut state: Texts<'_>, (text, out): (Va, WordOut)) -> Result<Step<Heap, Writing>, Halt> {
        if text.get() == 0 {
            state.guest.write(out.at(), &out.encoded(0))?;
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let units = match F::FAMILY {
            Encoding::Ansi => {
                let bytes = refuse_fault(state.guest.c_string(text, usize::MAX), ShlwapiCase::UnreadableText)?.ok_or_else(unreadable)?;
                widen(&bytes, state.code_page, Invalid::Replace).ok_or_else(unreadable)?
            }
            Encoding::Wide => refuse_fault(state.guest.wide_string(text, usize::MAX), ShlwapiCase::UnreadableText)?.ok_or_else(unreadable)?,
        };
        let size = Encoding::Wide.terminated(units.len()).ok_or_else(too_large)?;
        Ok(Step::Ask(Heap::Block(size), Writing { out: out.at().get(), wide: !out.is_narrow(), units }))
    }

    fn resume(mut state: Texts<'_>, Writing { out, wide, units }: Writing, block: Option<u32>) -> Result<Step<Heap, Writing>, Halt> {
        let block = block.ok_or_else(too_large)?;
        let bytes: Vec<u8> = units.iter().chain(core::iter::once(&0)).flat_map(|unit| unit.to_le_bytes()).collect();
        refuse_fault(state.guest.write(Va::new(block), &bytes), ShlwapiCase::OutOfHeap)?;
        let pointer = u64::from(block).to_le_bytes();
        let (low, _) = pointer.split_at(if wide { 8 } else { 4 });
        state.guest.write(Va::new(out), low)?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// 共有のブロックの確保を待つ間に覚えること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Filling {
    /// ブロックの持ち主。
    pub owner: Owner,
    /// 写す中身。
    pub contents: Vec<u8>,
}

/// `SHAllocShared(元, 大きさ, プロセス)`。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセス、読めない元、確保できない大きさは `Refused`
/// - 後: 元の写し (元が NULL なら 0) のブロックのハンドル。プロセス 0 なら最後のエラーは 0、他は変えない @test(sake-shlwapi-core::blocks::calls tests::a_shared_block_is_locked_and_freed) @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: ブロックを取った後で止まりうる
pub struct AllocShared;

impl Operation for AllocShared {
    type Args = (Va, DataLength, Number);
    type State<'a> = Sharing<'a>;
    type Ask = Heap;
    type Next = Filling;

    fn start(mut state: Sharing<'_>, (data, size, process): (Va, DataLength, Number)) -> Result<Step<Heap, Filling>, Halt> {
        let owner = owner_of(process.0, state.pid).ok_or(Halt::Refused(ShlwapiCase::SharedWithOtherProcess.into()))?;
        let whole = size.0.checked_add(HEAD).ok_or_else(too_large)?;
        let contents = if data.get() == 0 {
            Vec::new()
        } else {
            let len = usize::try_from(size.0).map_err(|_| too_large())?;
            refuse_fault(state.guest.read_vec(data, len), ShlwapiCase::UnreadableText)?
        };
        Ok(Step::Ask(Heap::Zeroed(whole), Filling { owner, contents }))
    }

    fn resume(mut state: Sharing<'_>, Filling { owner, contents }: Filling, block: Option<u32>) -> Result<Step<Heap, Filling>, Halt> {
        let shared = block.ok_or_else(too_large)?;
        refuse_fault(state.guest.write(Va::new(shared.wrapping_add(HEAD)), &contents), ShlwapiCase::OutOfHeap)?;
        state.blocks.insert(shared, owner);
        Ok(Step::Done(match owner {
            Owner::Here => Answer::new(shared),
            Owner::Nowhere => Answer::fail(WinError::SUCCESS, shared),
        }))
    }
}

/// 引数のプロセスの持ち主と、ブロック `shared` を作ったときの持ち主 (知らないハンドルなら `None`)。
fn owners(state: &Sharing<'_>, shared: u32, process: u32) -> Result<(Owner, Option<Owner>), Halt> {
    let asked = owner_of(process, state.pid).ok_or(Halt::Refused(ShlwapiCase::SharedWithOtherProcess.into()))?;
    Ok((asked, state.blocks.get(&shared).copied()))
}

/// 知らないハンドル。
fn unknown() -> Halt {
    Halt::Refused(ShlwapiCase::UnknownShared.into())
}

/// `SHLockShared(ハンドル, プロセス)`。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセスと、[`locked`] の拒むハンドルは `Refused`
/// - 後: [`locked`] の番地。最後のエラーは変えない @test(sake-shlwapi-core::blocks::calls tests::a_shared_block_is_locked_and_freed) @test(sake::guests shlmisc::the_default_host_matches_windows)
pub fn sh_lock_shared(state: Sharing<'_>, (shared, process): (Number, Number)) -> Result<Answer, Halt> {
    let (asked, kept) = owners(&state, shared.0, process.0)?;
    Ok(Answer::new(locked(shared.0, kept, asked).ok_or_else(unknown)?))
}

/// `SHUnlockShared(番地)`。
///
/// # 契約
/// - 拒む: SHLockShared の答えでない番地 (NULL は Windows 自身が落ちる) は `Refused`
/// - 後: 1。何も変えない @test(sake-shlwapi-core::blocks::calls tests::a_shared_block_is_locked_and_freed) @test(sake::guests shlmisc::the_default_host_matches_windows)
pub fn sh_unlock_shared(state: Sharing<'_>, (place,): (Va,)) -> Result<Answer, Halt> {
    let shared = place.get().wrapping_sub(HEAD);
    let kept = state.blocks.get(&shared).copied();
    if place.get() == 0 || locked(shared, kept, Owner::Here) != Some(place.get()) {
        return Err(unknown());
    }
    Ok(Answer::new(TRUE))
}

/// `SHFreeShared(ハンドル, プロセス)`。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセスと、[`freed`] の拒むハンドルは `Refused`
/// - 後: 1。[`freed`] が真ならブロックは無い。最後のエラーは変えない @test(sake-shlwapi-core::blocks::calls tests::a_shared_block_is_locked_and_freed) @test(sake::guests shlmisc::the_default_host_matches_windows)
pub struct FreeShared;

impl Operation for FreeShared {
    type Args = (Number, Number);
    type State<'a> = Sharing<'a>;
    type Ask = Heap;
    type Next = ();

    fn start(state: Sharing<'_>, (shared, process): (Number, Number)) -> Result<Step<Heap, ()>, Halt> {
        let (asked, kept) = owners(&state, shared.0, process.0)?;
        if !freed(shared.0, kept, asked).ok_or_else(unknown)? {
            return Ok(Step::Done(Answer::new(TRUE)));
        }
        state.blocks.remove(&shared.0);
        Ok(Step::Ask(Heap::Return(shared.0), ()))
    }

    fn resume(_: Sharing<'_>, (): (), _: Option<u32>) -> Result<Step<Heap, ()>, Halt> {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
