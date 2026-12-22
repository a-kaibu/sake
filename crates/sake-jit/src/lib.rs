//! 翻訳の統括 (sake-wasm の [`Translator`]) を sake の実行器 ([`Executor`]) にする継ぎ目。
//!
//! sake (実行時) は翻訳器に依存しない。翻訳したコードで動かす前段 (sake-node・sake-prof・sake-bench・
//! 試験) は、統括を [`Jit`] に包んで実行統括へ渡す。参照実行器と同じ契約で止まる。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。sake-lint の flux-scope。
#[cfg(flux)]
extern crate flux_core;

use sake::mem::Memory;
use sake::run::{Executor, WideExecutor};
use sake_cpu::Cpu;
use sake_cpu::exec::{Gate, Ran};
use sake_meter::Meter;
use sake_meter::jit::Stats;
use sake_isa::Addr64;
use sake_wasm::dispatch::{Broken, Engine, Translator};
use sake_wasm::shelf::Loader;
use sake_wasm::wide::dispatch::{Arch, Engine as WideEngine, WideTranslator};

/// 統括の障害の、人が読む理由。
///
/// # 契約
/// - 後: 障害の種類ごとに決まった文 @test(a_failing_engine_stops_the_run_with_its_error)
const fn reason<E>(broken: &Broken<E>) -> &'static str {
    match broken {
        Broken::Engine(_) => "Wasm の実行器が失敗した",
        Broken::Code(_) => "生成したコードが知らない理由で返った",
        Broken::Trap(_, _) => "生成したコードが知らないトラップを返した",
        Broken::NoFault => "生成したコードが失敗したアクセス無しに Fault で返った",
        Broken::Overrun => "生成したコードが実行量より多く実行した",
    }
}

/// 翻訳の統括を包んだ実行器。統括そのものは `.0` で触る (ブロックの数・網羅の記録など)。
pub struct Jit<E: Engine>(pub Translator<E, E::Module>);

impl<E: Engine> From<Translator<E, E::Module>> for Jit<E> {
    fn from(translator: Translator<E, E::Module>) -> Jit<E> {
        Jit(translator)
    }
}

/// 包んだ統括の問い (ブロックの数・内訳・網羅の記録) をそのまま使う。
impl<E: Engine> core::ops::Deref for Jit<E> {
    type Target = Translator<E, E::Module>;

    fn deref(&self) -> &Translator<E, E::Module> {
        &self.0
    }
}

impl<E: Engine> core::ops::DerefMut for Jit<E> {
    fn deref_mut(&mut self) -> &mut Translator<E, E::Module> {
        &mut self.0
    }
}

impl<E: Engine> Executor for Jit<E> {
    const METERED: bool = false;

    type Region = E::Region;

    fn begin(&mut self) -> E::Region {
        // 先に新しい領域を取る (実行器は、捨てた module を片付けるときに前の実行の内容を写さずに済む)。
        let region = self.0.engine_mut().region();
        self.0.forget();
        region
    }

    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&E::Region) -> Option<u32>)]
    fn blocks(region: &E::Region) -> Option<u32> {
        Some(sake_guestmem::region::BlockRegion::base(region))
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut R) -> Result<Ran, &str>)]
    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        self.0.run_metered(cpu, memory, gate, budget, meter).map_err(|broken| reason(&broken))
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        None
    }

    fn counts(&self) -> Option<Stats> {
        Some(self.0.stats())
    }

    fn identity(&self) -> String {
        let (profile, limits) = self.0.setup();
        format!("translator {} {profile:?} {limits:?}", core::any::type_name::<E>())
    }
}

/// 64 ビットの CPU の翻訳の統括を包んだ実行器。
pub struct WideJit<I, E: Loader<Addr64>>(pub WideTranslator<I, E, E::Module>);

impl<I: Arch, E: WideEngine<I>> WideExecutor<I::Cpu> for WideJit<I, E> {
    type Region = E::Region;
    type Exit = I::Exit;

    fn start(&mut self) -> E::Region {
        // 先に新しい領域を取る (実行器は、捨てた module を片付けるときに前の実行の内容を写さずに済む)。
        let region = self.0.engine_mut().region();
        self.0.forget();
        region
    }

    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&E::Region) -> Option<u32>)]
    fn base(region: &E::Region) -> Option<u32> {
        Some(sake_guestmem::region::BlockRegion::base(region))
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut I::Cpu, &mut Memory, u64) -> Result<(I::Exit, u64), &str>)]
    fn advance(&mut self, cpu: &mut I::Cpu, memory: &mut Memory<'_>, budget: u64) -> Result<(I::Exit, u64), &'static str> {
        let ran = self.0.run(cpu, memory, None, budget).map_err(|broken| reason(&broken))?;
        Ok((ran.exit, ran.steps))
    }
}
