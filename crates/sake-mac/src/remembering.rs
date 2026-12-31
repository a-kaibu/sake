//! Mac の実行に使う実行器: x64 の参照実行器に、解読した命令を覚えさせる。libSystem の呼び出しのたびに実行は
//! 区切れるので、覚えは区切りをまたいで持つ。

use sake_core::exec::WideExecutor;
use sake_guestmem::region::VecRegion;
use sake_mem::mem::Memory;
use sake_x64::Cpu;
use sake_x64::exec::{Decoded, Exit, run_remembering};

/// 解読を覚える参照実行器。
#[derive(Default)]
pub struct Remembering {
    decoded: Decoded,
}

impl WideExecutor<Cpu> for Remembering {
    type Region = VecRegion;
    type Exit = Exit;

    fn start(&mut self) -> VecRegion {
        VecRegion::default()
    }

    fn base(_: &VecRegion) -> Option<u32> {
        None
    }

    /// 参照実行器と同じに進む。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ止まり方・命令の数・CPU とメモリ @test(sake-mac::dynamic dynamic::every_dynamic_file_ends_as_on_macos)
    fn advance(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, budget: u64) -> Result<(Exit, u64), &'static str> {
        let ran = run_remembering(cpu, memory, None, budget, &mut self.decoded);
        Ok((ran.exit, ran.steps))
    }
}
