//! ハードウェアのブレークポイントと監視点のあるスレッドの実行。翻訳の実行器は使わず、参照の実行器で一命令ずつ進め、メモリの
//! 読み書きを見張る。当たりの判断は [`sake_linux_core::ptrace::hardware`]。

use sake_core::end::Broken;
use sake_cpu::{Flags, Masked};
use sake_process::space::Why;
use sake_cpu::exec::MemFault;
use sake_isa::{Address, Bus, Interpreted as _};
use sake_linux_core::ptrace::Layout;
use sake_linux_core::ptrace::hardware::{Hardware, Hits, Span, Stepped, Touch};

use super::{TRAPPED_HARDWARE, TRAPPED_STEP};
use sake_mem::guest::len64;

/// 一命令ずつ進められる CPU。
pub(super) trait Watchable {
    /// 番地の型。
    type Address: Address;
    /// 実行器の止まった理由。
    type Exit;
    /// 命令の形。
    const LAYOUT: Layout;

    /// 次の命令の番地。
    fn position(&self) -> Self::Address;
    /// フラグ。
    fn flags(&mut self) -> &mut Flags;
    /// 一命令を進め、止まった理由と、終えた命令の数を返す。
    fn one<B: Bus<Self::Address>>(&mut self, bus: &mut B) -> (Self::Exit, u64);
    /// 命令の数を使い切ったときの理由。
    fn spent() -> Self::Exit;
    /// `exit` で終わった命令の様子。
    fn ended(exit: &Self::Exit) -> Ended;
}

/// 命令の終わり方。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ended {
    /// 終えて、次へ進める。
    Completed,
    /// 終えて、一命令ごとの例外になった。
    Stepped,
    /// 失敗したか、他の理由で出た。
    Left,
}

impl Watchable for sake_x64::Cpu {
    type Address = sake_isa::Addr64;
    type Exit = sake_x64::exec::Exit;
    const LAYOUT: Layout = Layout::X64;

    fn position(&self) -> sake_isa::Addr64 {
        sake_isa::Addr64::new(self.rip)
    }

    fn flags(&mut self) -> &mut Flags {
        &mut self.flags
    }

    fn one<B: Bus<sake_isa::Addr64>>(&mut self, bus: &mut B) -> (sake_x64::exec::Exit, u64) {
        let ran = self.interpret(bus, 1);
        (ran.exit, ran.steps)
    }

    fn spent() -> sake_x64::exec::Exit {
        sake_x64::exec::Exit::Budget
    }

    fn ended(exit: &sake_x64::exec::Exit) -> Ended {
        match exit {
            sake_x64::exec::Exit::Budget => Ended::Completed,
            sake_x64::exec::Exit::Trap(sake_x64::inst::Trap::SingleStep) => Ended::Stepped,
            sake_x64::exec::Exit::Gate(_) | sake_x64::exec::Exit::Fault(_) | sake_x64::exec::Exit::Trap(_) | sake_x64::exec::Exit::Syscall | sake_x64::exec::Exit::Unsupported(_) | sake_x64::exec::Exit::TimeStamp | sake_x64::exec::Exit::LoadSegment(_) | sake_x64::exec::Exit::System(_) | sake_x64::exec::Exit::Far(_) => Ended::Left,
        }
    }
}

impl Watchable for sake_cpu::Cpu {
    type Address = u32;
    type Exit = sake_cpu::exec::Exit;
    const LAYOUT: Layout = Layout::I386;

    fn position(&self) -> u32 {
        self.eip
    }

    fn flags(&mut self) -> &mut Flags {
        &mut self.flags
    }

    fn one<B: Bus>(&mut self, bus: &mut B) -> (sake_cpu::exec::Exit, u64) {
        let ran = sake_cpu::exec::run(self, bus, None, 1);
        (ran.exit, ran.steps)
    }

    fn spent() -> sake_cpu::exec::Exit {
        sake_cpu::exec::Exit::Budget
    }

    fn ended(exit: &sake_cpu::exec::Exit) -> Ended {
        match exit {
            sake_cpu::exec::Exit::Budget => Ended::Completed,
            sake_cpu::exec::Exit::Trap(sake_cpu::inst::Trap::SingleStep) => Ended::Stepped,
            sake_cpu::exec::Exit::Gate(_) | sake_cpu::exec::Exit::Fault(_) | sake_cpu::exec::Exit::Trap(_) | sake_cpu::exec::Exit::Unsupported(_) | sake_cpu::exec::Exit::TimeStamp | sake_cpu::exec::Exit::LoadSegment(_) => Ended::Left,
        }
    }
}

/// メモリの読み書きで当たったスロットを集める。
struct Watching<'a, B> {
    bus: &'a mut B,
    hardware: &'a Hardware,
    hits: Hits,
}

impl<B> Watching<'_, B> {
    fn note<A: Address>(&mut self, touch: Touch, at: A, length: usize) {
        let span = Span { at: at.since(A::default()), length: len64(length) };
        self.hits = self.hits.merged(self.hardware.touched(touch, span));
    }
}

impl<A: Address, B: Bus<A>> Bus<A> for Watching<'_, B> {
    fn load(&mut self, addr: A, out: &mut [u8]) -> Result<(), MemFault<A>> {
        self.bus.load(addr, out)?;
        self.note(Touch::Read, addr, out.len());
        Ok(())
    }

    fn fetch(&mut self, addr: A, out: &mut [u8]) -> Result<(), MemFault<A>> {
        self.bus.fetch(addr, out)
    }

    fn store(&mut self, addr: A, data: &[u8]) -> Result<(), MemFault<A>> {
        self.bus.store(addr, data)?;
        self.note(Touch::Write, addr, data.len());
        Ok(())
    }
}

/// 番地 `at` の命令が、繰り返しの文字列命令か。
fn repeats<C: Watchable, B: Bus<C::Address>>(bus: &mut B, at: C::Address) -> bool {
    let mut code = Vec::new();
    for offset in 0..15 {
        let mut byte = [0];
        // (命令の後ろのページが無ければ、そこまでを見る)
        if bus.fetch(at.plus(offset), &mut byte).is_err() {
            break;
        }
        code.extend(byte);
    }
    C::LAYOUT.repeats(&code)
}

/// 進めた結果。
pub(super) struct Watched<E> {
    /// 止まった理由。
    pub(super) exit: E,
    /// 終えた命令の数。
    pub(super) steps: u64,
    /// 当たったスロット (命令の前の実行の当たりか、終えた命令のデータの当たり)。
    pub(super) hits: Hits,
}

/// `cpu` を `hardware` を見張りながら、当たるか他の理由で止まるまで、最大 `budget` 命令進める。
///
/// # 契約
/// - 後: 実行の当たりは命令を行わずに止め RF を立てる。データの当たりは命令を終えて止める (繰り返しの途中なら RF を立てる) @test(ptrace_behaves_like_linux)
pub(super) fn run<C: Watchable, B: Bus<C::Address>>(cpu: &mut C, bus: &mut B, hardware: &Hardware, budget: u64) -> Watched<C::Exit> {
    let mut steps = 0_u64;
    while steps < budget {
        let at = cpu.position();
        if !cpu.flags().any(Flags::RF) {
            let hits = hardware.executes(at.since(C::Address::default()));
            if !hits.is_empty() {
                raise(cpu.flags(), Flags::RF);
                return Watched { exit: C::spent(), steps, hits };
            }
        }
        let mut watching = Watching { bus: &mut *bus, hardware, hits: Hits::default() };
        let (exit, done) = cpu.one(&mut watching);
        let hits = watching.hits;
        steps = steps.saturating_add(done);
        let stays = cpu.position() == at;
        if !stays || (done > 0 && !repeats::<C, B>(bus, at)) {
            lower(cpu.flags(), Flags::RF);
        } else if !hits.is_empty() {
            raise(cpu.flags(), Flags::RF);
        }
        if C::ended(&exit) != Ended::Completed || !hits.is_empty() {
            return Watched { exit, steps, hits };
        }
    }
    Watched { exit: C::spent(), steps, hits: Hits::default() }
}

const fn raise(flags: &mut Flags, bit: u32) {
    *flags = flags.with(Masked { mask: bit, value: bit });
}

const fn lower(flags: &mut Flags, bit: u32) {
    *flags = flags.with(Masked { mask: bit, value: 0 });
}

/// 監視点があれば `run` で、無ければ実行器の `plain` で進める。
///
/// # 契約
/// - 後: 監視点の無いスレッドは `plain` の結果で、当たりは無い @test(ptrace_behaves_like_linux)
pub(super) fn advance<C: Watchable, B: Bus<C::Address>>(cpu: &mut C, bus: &mut B, hardware: &Hardware, budget: u64, plain: impl FnOnce(&mut C, &mut B, u64) -> Result<(C::Exit, u64), Broken>) -> Result<Watched<C::Exit>, Broken> {
    if hardware.armed() {
        return Ok(run(cpu, bus, hardware, budget));
    }
    let (exit, steps) = plain(cpu, bus, budget)?;
    Ok(Watched { exit, steps, hits: Hits::default() })
}

impl<E> Watched<E> {
    /// kome へ返す理由。当たりの停止は処理を待ち、他は `otherwise`。
    ///
    /// # 契約
    /// - 後: 当たりがあれば `Why::Trap` @test(ptrace_behaves_like_linux)
    pub(super) const fn why(&self, otherwise: Why) -> Why {
        if self.hits.is_empty() { otherwise } else { Why::Trap }
    }
}

/// `exit` と当たり `hits` の #DB の si_code。DR6 を置き直す。当たりも一命令ごとの例外も無ければ `None`。
///
/// # 契約
/// - 後: 一命令ごとの例外は TRAP_TRACE、当たりだけなら TRAP_HWBKPT。失敗した命令のデータの当たりは数えない @test(ptrace_behaves_like_linux)
pub(super) fn debugged<C: Watchable>(hardware: &mut Hardware, exit: &C::Exit, hits: Hits) -> Option<u32> {
    let ended = C::ended(exit);
    let hits = if ended == Ended::Left { Hits::default() } else { hits };
    if ended == Ended::Stepped {
        hardware.trapped(hits, Stepped::Single);
        // (当たりの無い一命令ごとの例外は、CPU の例外として記録する)
        return (!hits.is_empty()).then_some(TRAPPED_STEP);
    }
    if hits.is_empty() {
        return None;
    }
    hardware.trapped(hits, Stepped::Not);
    Some(TRAPPED_HARDWARE)
}
