//! 参照実行器を、ゲストのメモリ ([`Memory`]) の上で動かす口。

use sake_isa::Addr64;

use crate::mem::Memory;

/// 32 ビットの命令を、止まる理由が生じるまで、最大 `budget` 個実行する ([`sake_cpu::exec::run`])。
///
/// # 契約
/// - 後: [`sake_cpu::exec::run`] と同じ止まり方・命令の数・状態 @test(sake::headless any_working_host_matches_windows)
/// - 変える: cpu, memory
///
/// 篩型で絞らない: 実行量は全ての値を受け付ける (残りを数えるだけ)
#[flux_rs::spec(fn(&mut sake_cpu::Cpu, &mut Memory, Option<sake_cpu::exec::Gate>, u64) -> sake_cpu::exec::Ran)]
pub fn narrow(cpu: &mut sake_cpu::Cpu, memory: &mut Memory<'_>, gate: Option<sake_cpu::exec::Gate>, budget: u64) -> sake_cpu::exec::Ran {
    sake_cpu::exec::run(cpu, memory, gate, budget)
}

/// x64 の命令を、止まる理由が生じるまで、最大 `budget` 個実行する ([`sake_x64::exec::run`])。
///
/// # 契約
/// - 後: [`sake_x64::exec::run`] と同じ止まり方・命令の数・状態 @test(sake::win64 every_listed_function_is_called)
/// - 変える: cpu, memory
///
/// 篩型で絞らない: 実行量は全ての値を受け付ける (残りを数えるだけ)
#[flux_rs::spec(fn(&mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64) -> sake_x64::exec::Ran)]
pub fn wide(cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64) -> sake_x64::exec::Ran {
    sake_x64::exec::run(cpu, memory, gate, budget)
}
