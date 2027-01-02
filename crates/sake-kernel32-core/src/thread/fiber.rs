//! ファイバー (`ConvertThreadToFiber`・`CreateFiber`・`SwitchToFiber` など): 一つのスレッドの上で、スタックとレジスタの組を
//! 切り替えて動かす。
//!
//! 切り替えで替わるのは、レジスタ、スタックの範囲と例外の登録 (スレッド環境の欄)、FLS の欄と、ゲストの関数を呼んでいる途中の
//! 続き (型 `P`)。最後のエラーと TLS はスレッドに残る。測った決まりは docs/measured/kernel32.md のファイバーの章。

use kome::ThreadId;
use sake_cpu::{Cpu, Regs};
use sake_mem::guest::{PageLen, Va};
use sake_ordered::BTreeMap;
use sake_pe::StackSizes;
use sake_save::Save;
use sake_winapi::alloc::Blocks;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::fls::{Fls, Turn};

pub mod calls;
pub mod deleting;
#[cfg(kani)]
mod proofs;
pub mod switch;
#[cfg(test)]
mod tests;

/// スレッド環境の、今のファイバー (NT_TIB の FiberData) の場所。
pub const TEB_FIBER: u32 = 0x10;
/// ファイバーでないスレッドのその欄の値 (NT_TIB の Version)。
pub const NOT_A_FIBER: u32 = 0x1E00;

/// ファイバーのスタック。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Stack {
    /// 確保の先頭 (放すときに使う)。
    pub allocation: Va,
    /// スレッド環境の StackBase (上の端)。
    pub top: u32,
    /// スレッド環境の StackLimit (下の端)。
    pub limit: u32,
}

/// x87 の制御の語と MXCSR。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Floats {
    /// x87 の制御語。
    pub x87: u16,
    /// MXCSR。
    pub sse: u16,
}

impl Floats {
    /// 新しいファイバーの始めの値 (x87 は 53 ビットの精度、SSE は全ての例外を隠す)。
    pub const FRESH: Self = Self { x87: 0x27F, sse: 0x1F80 };

    /// `cpu` の今の値。
    const fn of(cpu: &Cpu) -> Self {
        Self { x87: cpu.fpu.control(), sse: cpu.sse.mxcsr_bits() }
    }
}

/// 眠っているファイバーの、続けるのに要るもの。
#[derive(Debug, Save)]
pub struct Asleep<P> {
    /// SwitchToFiber から戻った所のレジスタ。
    regs: Regs,
    /// 例外の登録の連なりの先頭。
    chain: u32,
    stack: Stack,
    /// 呼び出し中のゲストの手続き。
    callbacks: Vec<P>,
}

/// 一度も動いていないファイバーの始め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Begin {
    /// 始める関数の番地。
    pub start: u32,
    /// 関数に渡す値。
    pub parameter: u32,
    /// 確保したスタック。
    pub stack: Stack,
}

/// ファイバーがどこにいるか。
#[derive(Debug, Save)]
enum Place<P> {
    /// スレッドの上で動いている。どのスレッドかは [`Fibers`] の `current` が持つ。
    Running,
    /// 作ってから一度も動いていない。
    Fresh(Begin),
    /// 切り替えて離れた。
    Asleep(Box<Asleep<P>>),
    /// 動いていたスレッドが終わった (スタックは無い)。
    Ended,
}

/// 渡された番地のファイバーが、呼んだスレッドから見てどうあるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// 呼んだスレッドの今のファイバー。
    Current,
    /// 眠っているか、まだ動いていない。
    Ready,
    /// 他のスレッドの上で動いている。
    Elsewhere,
    /// 動いていたスレッドが終わった。
    Ended,
}

/// 一つのファイバー。
#[derive(Debug, Save)]
struct Fiber<P> {
    /// 制御の値を持つファイバーなら、眠る間の (まだ動いていなければ始めの) 値。
    floats: Option<Floats>,
    place: Place<P>,
}

/// プロセスのファイバー。`P` は、眠る間に預かる、呼び出し中のゲストの手続きの続き。
#[derive(Debug, Save)]
pub struct Fibers<P> {
    /// 記録の番地から。
    known: BTreeMap<u32, Fiber<P>>,
    /// スレッドの上で今動いているファイバー。
    current: BTreeMap<ThreadId, u32>,
}

impl<P> Default for Fibers<P> {
    fn default() -> Self {
        Self { known: BTreeMap::new(), current: BTreeMap::new() }
    }
}

impl<P> Fibers<P> {
    /// `thread` の上で動いているファイバーの記録の番地。ファイバーでなければ `None`。
    ///
    /// # 契約
    /// - 後: ファイバーにしたスレッドなら今のファイバー @test(any_switches_give_every_fiber_back_its_own_state)
    #[must_use]
    pub fn current(&self, thread: ThreadId) -> Option<u32> {
        self.current.get(&thread).copied()
    }

    /// 終わったスレッドの上で動いていたファイバーを、スタックの無いものにする (スタックはスレッドと一緒に放す)。
    ///
    /// # 契約
    /// - 後: スレッドは今のファイバーを持たず、そのファイバーは消すことだけができる @test(any_switches_give_every_fiber_back_its_own_state)
    pub fn thread_exited(&mut self, thread: ThreadId) {
        if let Some(record) = self.current.remove(&thread)
            && let Some(fiber) = self.known.get_mut(&record)
        {
            fiber.place = Place::Ended;
        }
    }

    /// 記録 `record` のファイバーの、スレッド `thread` から見た様子。知らない番地なら `None`。
    fn standing(&self, thread: ThreadId, record: u32) -> Option<Standing> {
        let fiber = self.known.get(&record)?;
        Some(match fiber.place {
            Place::Running if self.current(thread) == Some(record) => Standing::Current,
            Place::Running => Standing::Elsewhere,
            Place::Fresh(_) | Place::Asleep(_) => Standing::Ready,
            Place::Ended => Standing::Ended,
        })
    }

    /// スレッド `thread` を、記録 `record` のファイバーにする。
    fn convert(&mut self, thread: ThreadId, record: u32, floats: Option<Floats>) {
        self.known.insert(record, Fiber { floats, place: Place::Running });
        self.current.insert(thread, record);
    }

    /// スレッド `thread` をファイバーでなくする。答えは今のファイバーだった記録。
    fn revert(&mut self, thread: ThreadId) -> Option<u32> {
        let record = self.current.remove(&thread)?;
        self.known.remove(&record);
        Some(record)
    }

    /// `turn.from` を `left` で眠らせ、`turn.to` を `thread` の上で動かす。答えは動かすファイバーのいた所と、戻す制御の値。
    fn turn(&mut self, thread: ThreadId, turn: Turn, (left, now): (Asleep<P>, Floats)) -> Option<(Place<P>, Option<Floats>)> {
        let from = self.known.get_mut(&turn.from)?;
        from.place = Place::Asleep(Box::new(left));
        from.floats = left_floats(from.floats, now);
        let to = self.known.get_mut(&turn.to)?;
        let place = core::mem::replace(&mut to.place, Place::Running);
        let kept = to.floats;
        self.current.insert(thread, turn.to);
        Some((place, kept))
    }
}

/// 制御の値 `now` のスレッドを離れるファイバーの、眠る間に持つ値。`kept` は前に持っていた値。
///
/// # 契約
/// - 後: 制御の値を持つファイバーなら `now`、他は `None` @kani(fiber_floats)
const fn left_floats(kept: Option<Floats>, now: Floats) -> Option<Floats> {
    match kept {
        Some(_) => Some(now),
        None => None,
    }
}

/// 呼んだスレッドの、切り替えで替わるもの。
pub struct Running<'a, P> {
    /// CPU の状態。
    pub cpu: &'a mut Cpu,
    /// スタックの確保の先頭。
    pub stack: &'a mut Va,
    /// 呼び出し中のゲストの手続き。
    pub callbacks: &'a mut Vec<P>,
}

/// ファイバーの関数を呼んだスレッドと、そのプロセス。
pub trait Fibered: Blocks + Sized {
    /// 呼び出し中のゲストの手続きの続き。
    type Saved;

    /// 呼んだスレッド。
    fn thread(&self) -> ThreadId;

    /// スレッド環境の番地。
    ///
    /// # Errors
    ///
    /// スレッドの状態が無い内部の障害。
    fn environment(&self) -> Result<Va, Halt>;

    /// スレッドの今の状態。
    ///
    /// # Errors
    ///
    /// スレッドの状態が無い内部の障害。
    fn running(&mut self) -> Result<Running<'_, Self::Saved>, Halt>;

    /// プロセスのファイバー。
    fn fibers(&mut self) -> &mut Fibers<Self::Saved>;

    /// ファイバーごとの記憶域。
    fn fls(&mut self) -> &mut Fls<ThreadId>;

    /// 実行ファイルのヘッダの、スタックの大きさ。
    fn stack_sizes(&self) -> StackSizes;

    /// 例外の登録の連なりの、底のハンドラ。
    fn bottom(&self) -> u32;

    /// スタックにする `len` バイトを取る。場所か資源が無ければ `None`。
    ///
    /// # Errors
    ///
    /// カーネルの障害。
    fn reserve(&mut self, len: PageLen) -> Result<Option<Va>, Halt>;

    /// 先頭が `allocation` のスタックを放す。
    ///
    /// # Errors
    ///
    /// カーネルの障害。
    fn unmap(&mut self, allocation: Va) -> Result<(), Halt>;
}

/// 呼んだプロセスのメモリ。
fn guest<S: Fibered>(state: &mut S) -> Guest<'_> {
    let process = state.process();
    Guest::new(state, process)
}
