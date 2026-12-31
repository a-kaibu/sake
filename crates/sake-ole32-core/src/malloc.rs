//! 作業の割り当て器 (ole32 の `CoTaskMemAlloc` などと `CoGetMalloc` の IMalloc、shell32 の `SHGetMalloc` も同じもの)。
//!
//! 全て Windows 実機 (guest/shmalloc.golden) で測った。
//! - CoGetMalloc(1) と SHGetMalloc は S_OK で、何度呼んでも同じ一つの IMalloc を書く。最後のエラーは変えない。
//! - AddRef と Release はいつも 1 を返す (オブジェクトはプロセスに一つで消えない)。
//! - Alloc(n) は 8 バイトの境の、プロセスのヒープのブロック (n が 0 でも NULL でない)。GetSize は頼んだ大きさ、NULL は
//!   0xFFFFFFFF。DidAlloc はそのブロックに 1、NULL に -1、ブロックでない番地 (スタック) に 0。
//! - Realloc はブロックを伸ばして前の中身を残す。NULL の Realloc は新しいブロック。Free(NULL) と HeapMinimize は何もしない。
//! - CoTaskMemAlloc と CoTaskMemFree は同じヒープの Alloc と Free (guest/comdsound.golden の alloc・free)。
//! - 大きさ 0 の Realloc はブロックを解放して NULL (NULL の大きさ 0 は新しい大きさ 0 のブロック)。CoTaskMemRealloc も同じ
//!   (guest/guidtext.golden の realloc.*・malloc.realloc.*)。
//! - 取れない大きさの Alloc と Realloc は NULL で最後のエラーを ERROR_NOT_ENOUGH_MEMORY にし、前のブロックは残る
//!   (guest/guidtext.golden の *.huge)。他はどの関数も最後のエラーを変えない。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ByteSize, PortableArgs, WordOut};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::Ole32Case;
use crate::guid::calls::S_OK;
use crate::out::give_pointer;

#[cfg(kani)]
mod proofs;
pub mod imalloc;
#[cfg(test)]
mod tests;

/// CoGetMalloc の dwMemContext に渡す MEMCTX_TASK (他の値は予約で、Windows で測っていない)。
const MEMCTX_TASK: u32 = 1;
/// IMalloc::DidAlloc の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Did {
    /// NULL (-1)。
    Null,
    /// この割り当て器のブロック (1)。
    Ours,
    /// ブロックでない番地 (0)。
    Other,
}

/// DidAlloc の答えの語。
///
/// # 契約
/// - 後: NULL は 0xFFFFFFFF (-1)、ブロックは 1、他は 0 (guest/shmalloc.golden の did.*) @test(sake::guests shmalloc::the_default_host_matches_windows) @kani(ole32_malloc_answers)
const fn did_word(did: Did) -> u32 {
    match did {
        Did::Null => u32::MAX,
        Did::Ours => 1,
        Did::Other => 0,
    }
}

/// 番地 `block` と、それがプロセスのヒープの使っているブロックか `ours` からの DidAlloc の答え。
///
/// # 契約
/// - 後: NULL は `Null`、ブロックなら `Ours`、他は `Other` @test(sake::guests shmalloc::the_default_host_matches_windows) @kani(ole32_malloc_answers)
const fn did_of(block: u32, ours: bool) -> Did {
    if block == 0 {
        Did::Null
    } else if ours {
        Did::Ours
    } else {
        Did::Other
    }
}

/// CoGetMalloc の文脈 `context` が Windows で測った MEMCTX_TASK か。
///
/// # 契約
/// - 後: `context` が 1 なら真 @kani(ole32_malloc_gate)
const fn task_context(context: u32) -> bool {
    context == MEMCTX_TASK
}

/// 番地 `block` の解放を受けるか (`freed` はヒープのブロックとして解放できたか)。
///
/// # 契約
/// - 拒む: NULL でなく、ブロックとして解放できなかった番地は `NotHeapBlock`
/// - 後: NULL か、解放できたブロックなら `Ok` @kani(ole32_task_free)
const fn freed_or_null(block: u32, freed: bool) -> Result<(), Ole32Case> {
    if block == 0 || freed { Ok(()) } else { Err(Ole32Case::NotHeapBlock) }
}

/// Realloc のブロックの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resizing {
    /// NULL: 新しいブロックを取る。
    Fresh,
    /// 大きさ 0: ブロックを解放して NULL を返す。
    Free,
    /// ブロックを伸縮する。
    Resize,
}

/// 番地 `block` を大きさ `size` にする Realloc の扱い。
///
/// # 契約
/// - 後: NULL なら大きさによらず `Fresh`、他は大きさ 0 なら `Free`、0 でなければ `Resize` (guest/guidtext.golden の realloc.*) @kani(ole32_resizing)
const fn resizing(block: u32, size: u32) -> Resizing {
    match (block, size) {
        (0, _) => Resizing::Fresh,
        (_, 0) => Resizing::Free,
        _ => Resizing::Resize,
    }
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// ブロックを取ったか伸縮した。
    Block,
    /// ブロックを放した。
    Freed(u32),
    /// 大きさを聞いた。
    Size,
    /// 番地が自分のヒープのブロックか聞いた。
    Ours(u32),
}

/// ヒープの頼みの一手。
type Flow = Step<Heap, Waiting>;

/// 大きさ `size` のブロックを頼む (IMalloc::Alloc と CoTaskMemAlloc、NULL の伸縮)。
const fn take(size: u32) -> Flow {
    Step::Ask(Heap::Take(size), Waiting::Block)
}

/// ブロック `block` を返す (IMalloc::Free と CoTaskMemFree)。NULL は何もしない。
const fn give_back(block: u32) -> Flow {
    if block == 0 { Step::Done(Answer::new(0)) } else { Step::Ask(Heap::Free(block), Waiting::Freed(block)) }
}

/// ブロック `block` を `size` バイトにする (IMalloc::Realloc と CoTaskMemRealloc)。
const fn resize(block: u32, size: u32) -> Flow {
    match resizing(block, size) {
        Resizing::Fresh => take(size),
        Resizing::Free => give_back(block),
        Resizing::Resize => Step::Ask(Heap::Resize { block, size }, Waiting::Block),
    }
}

/// 頼みが済んだ後の答え。
///
/// # 契約
/// - 拒む: ブロックでない番地の解放・伸縮・大きさは `NotHeapBlock`
/// - 後: ブロックの先頭で最後のエラーは変えない。取れなければ NULL で最後のエラーを ERROR_NOT_ENOUGH_MEMORY にする @test(sake::guests guidtext::the_default_host_matches_windows)
fn heaped(next: Waiting, reply: Heaped) -> Result<Flow, Halt> {
    let foreign = || Halt::Refused(Ole32Case::NotHeapBlock.into());
    Ok(Step::Done(match (next, reply) {
        (Waiting::Block, Heaped::Block(Some(block))) => Answer::new(block),
        (Waiting::Block, Heaped::Block(None)) => Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0),
        (Waiting::Freed(block), Heaped::Freed(freed)) => {
            freed_or_null(block, freed).map_err(|case| Halt::Refused(case.into()))?;
            Answer::new(0)
        }
        (Waiting::Size, Heaped::Size(size)) => Answer::new(size.ok_or_else(foreign)?),
        (Waiting::Ours(block), Heaped::Size(size)) => Answer::new(did_word(did_of(block, size.is_some()))),
        (Waiting::Block, Heaped::Foreign) => return Err(foreign()),
        (Waiting::Block | Waiting::Freed(_) | Waiting::Size | Waiting::Ours(_), _) => {
            return Err(Halt::Broken(sake_core::end::Broken::State("ヒープの頼みの続きに、別の済み方が届いた")));
        }
    }))
}

/// ヒープだけを頼む関数を、引数 `$args`・借りる状態 `$state`・始め方 `$start` で作る。
macro_rules! heap_operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, $state:ty, $start:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = $state;
            type Ask = Heap;
            type Next = Waiting;

            fn start(state: Self::State<'_>, args: Self::Args) -> Result<Flow, Halt> {
                $start(state, args)
            }

            fn resume(_: Self::State<'_>, next: Waiting, reply: Heaped) -> Result<Flow, Halt> {
                heaped(next, reply)
            }
        }
    };
}

pub(crate) use heap_operation;

heap_operation!(
    /// `CoTaskMemAlloc(大きさ)`。
    CoTaskMemAlloc, (ByteSize,), (), |(), (size,): (ByteSize,)| Ok(take(size.0))
);

heap_operation!(
    /// `CoTaskMemFree(ブロック)`。
    CoTaskMemFree, (Va,), (), |(), (block,): (Va,)| Ok(give_back(block.get()))
);

heap_operation!(
    /// `CoTaskMemRealloc(ブロック, 大きさ)`。
    CoTaskMemRealloc, (Va, ByteSize), (), |(), (block, size): (Va, ByteSize)| Ok(resize(block.get(), size.0))
);

/// IMalloc の番地を受けた後に書く出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Giving {
    /// 出力先。
    out: WordOut,
}

/// IMalloc を書き出す関数の引数の受け方。
pub trait MallocCall {
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数を確かめて出力先を返す。
    ///
    /// # Errors
    ///
    /// 扱わない引数。
    fn out(args: Self::Args) -> Result<WordOut, Halt>;
}

/// ole32 の `CoGetMalloc(文脈, 出力先)`。
pub struct CoGet;

impl MallocCall for CoGet {
    type Args = (Number, WordOut);

    fn out((context, out): Self::Args) -> Result<WordOut, Halt> {
        if task_context(context.0) { Ok(out) } else { Err(Halt::Refused(Ole32Case::OtherMemoryContext.into())) }
    }
}

/// shell32 の `SHGetMalloc(出力先)`。
pub struct ShGet;

impl MallocCall for ShGet {
    type Args = (WordOut,);

    fn out((out,): Self::Args) -> Result<WordOut, Halt> {
        Ok(out)
    }
}

/// CoGetMalloc と SHGetMalloc。
///
/// # 契約
/// - 拒む: MEMCTX_TASK でない CoGetMalloc の文脈 (Windows で測っていない)、NULL か書けない出力先は `Unsupported`
/// - 後: プロセスにただ一つの IMalloc を出力先へ番地の幅で書いて S_OK。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
///
/// `A` はプロセスにただ一つの IMalloc (無ければ作る) を頼み、その番地を受ける。
pub struct GetMalloc<A, C>(PhantomData<(A, C)>);

impl<A: Ask<Reply = u32> + Default, C: MallocCall> Operation for GetMalloc<A, C> {
    type Args = C::Args;
    type State<'a> = Guest<'a>;
    type Ask = A;
    type Next = Giving;

    fn start(_: Self::State<'_>, args: Self::Args) -> Result<Step<A, Giving>, Halt> {
        Ok(Step::Ask(A::default(), Giving { out: C::out(args)? }))
    }

    fn resume(mut guest: Self::State<'_>, Giving { out }: Giving, malloc: u32) -> Result<Step<A, Giving>, Halt> {
        give_pointer(&mut guest, out, malloc)?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
