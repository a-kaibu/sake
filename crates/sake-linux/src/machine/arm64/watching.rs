//! ハードウェアのブレークポイントと監視点のある Arm64 のスレッドの実行。参照の実行器で一命令ずつ進め、当たる読み書きはメモリの
//! 失敗にして命令を行わせない (本物は命令の前に例外になる)。当たりの判断は [`sake_linux_core::ptrace::arm_hardware`]。

use sake_arm64::Cpu;
use sake_arm64::exec::Exit;
use sake_cpu::exec::MemFault;
use sake_isa::{Access, Addr64, Bus, Cause, Interpreted as _};
use sake_linux_core::ptrace::arm_hardware::ArmHardware;
use sake_linux_core::ptrace::hardware::{Span, Touch};
use sake_mem::guest::len64;

/// 監視点に当たる読み書きを断る。
struct Trapping<'a, B> {
    bus: &'a mut B,
    hardware: &'a ArmHardware,
    hit: Option<u64>,
}

impl<B> Trapping<'_, B> {
    /// `addr` からの `length` バイトが当たれば、その番地を覚えて失敗にする。
    fn trap(&mut self, touch: Touch, addr: Addr64, length: usize) -> Result<(), MemFault<Addr64>> {
        let Some(at) = self.hardware.watched(touch, Span { at: addr.get(), length: len64(length) }) else { return Ok(()) };
        self.hit = Some(at);
        let access = match touch {
            Touch::Read => Access::Read,
            Touch::Write => Access::Write,
        };
        Err(MemFault { addr: Addr64::new(at), access, cause: Cause::Protection })
    }
}

impl<B: Bus<Addr64>> Bus<Addr64> for Trapping<'_, B> {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.trap(Touch::Read, addr, out.len())?;
        self.bus.load(addr, out)
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.bus.fetch(addr, out)
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        self.trap(Touch::Write, addr, data.len())?;
        self.bus.store(addr, data)
    }
}

/// 進めた結果。
pub(super) struct Watched {
    /// 止まった理由。
    pub(super) exit: Exit,
    /// 終えた命令の数。
    pub(super) steps: u64,
    /// 当たりの `si_addr` (ブレークポイントは命令の番地、監視点は触れる番地)。
    pub(super) hit: Option<u64>,
}

/// `cpu` を `hardware` を見張りながら、当たるか他の理由で止まるまで、最大 `budget` 命令進める。
///
/// # 契約
/// - 後: 当たった命令は行わずに止める @test(sake-linux::arm64 arm64::programs_end_like_linux)
pub(super) fn run<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, hardware: &ArmHardware, budget: u64) -> Watched {
    let mut steps = 0_u64;
    while steps < budget {
        if hardware.breaks_at(cpu.pc) {
            return Watched { exit: Exit::Budget, steps, hit: Some(cpu.pc) };
        }
        let mut trapping = Trapping { bus: &mut *bus, hardware, hit: None };
        let ran = cpu.interpret(&mut trapping, 1);
        let hit = trapping.hit;
        steps = steps.saturating_add(ran.steps);
        if hit.is_some() || ran.exit != Exit::Budget {
            return Watched { exit: ran.exit, steps, hit };
        }
    }
    Watched { exit: Exit::Budget, steps, hit: None }
}
