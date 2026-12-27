//! x64 から呼んだ両方の幅の関数の引数の値。

use sake_cpu::exec::MemFault;
use sake_win64::call;
use sake_x64::Cpu;

use super::gate::{INTEGER_ARGS, near};
use super::single::registers;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::Api;
use crate::win::env::abi::{self, Guest};
use crate::win::portable::Class;
use crate::win::{Env, Windows, state};

impl Windows {
    /// x64 の呼び出しの引数の値。小数は XMM レジスタから読む。可変長引数の列があれば、RCX・RDX・R8・R9 を呼び出し元の置き場
    /// (戻り先の上の 32 バイト) へ書き戻して、その番の値を列の番地にする。置き場の先にはスタックの引数が続くので、列は 8 バイトごとに並ぶ。
    ///
    /// # 契約
    /// - 拒む: 引数の数が合わないか、可変長引数の列のスタックが 4 GiB より上なら `End`
    /// - 後: 上の通り。置き場へ書けなければ失敗した番地 @test(sake::guests x64wsprintf::the_default_host_matches_windows)
    pub(super) fn slot_values(&self, env: &mut Env<'_>, cpu: &Cpu, spec: &Api) -> Result<Result<Vec<u64>, MemFault>, End> {
        let count = usize::from(spec.wide_args);
        let stack = match self.spilled_values(env, cpu, call::stacked(count))? {
            Ok(stack) => stack,
            Err(fault) => return Ok(Err(fault)),
        };
        let classes = (spec.classes)();
        let mut values = call::integer_values(count, registers(cpu, &classes), &stack).ok_or(state("引数の数"))?;
        let Some((at, value)) = classes.iter().zip(values.iter_mut()).enumerate().find_map(|(at, (class, value))| (*class == Class::VaList).then_some((at, value))) else { return Ok(Ok(values)) };
        let home = near(cpu.rip, cpu.reg(sake_x64::Reg::Rsp).wrapping_add(8))?;
        let spilled: Vec<u8> = INTEGER_ARGS.iter().flat_map(|reg| cpu.reg(*reg).to_le_bytes()).collect();
        *value = call::listed_at(home, u8::try_from(at).map_err(|_| state("引数の番"))?);
        Ok(abi::write_bytes(self.core.process, env, Va::new(home), &spilled).or_fault()?.map(|()| values))
    }
}
