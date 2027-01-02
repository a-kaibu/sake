//! 模型のモジュールの export の表。

use sake_pe::Symbol;
use sake_winapi::step::Halt;

use super::super::state;
use super::world::World;
use crate::finding::procs::{Exported, Exports};

/// 模型の入口の種類と番号から作る番地。
pub(super) fn at(base: u32, symbol: &Symbol) -> Option<u32> {
    let number = match symbol {
        Symbol::Ordinal(number) => u32::from(*number),
        Symbol::Name(name) => name.strip_prefix('F')?.parse().ok()?,
    };
    (1..=4).contains(&number).then(|| base.saturating_add(number.saturating_mul(0x10)))
}

/// 表の関数の入口の始まり。
pub(super) const GATES: u32 = 0x6000_0000;
/// ゲストの中で動く関数の始まり。
pub(super) const INSIDE: u32 = 0x5000_0000;

impl Exports for World {
    fn exe_export(&mut self, symbol: &Symbol) -> Result<Option<u32>, Halt> {
        Ok(at(super::world::EXE.0, symbol))
    }

    fn placed_export(&mut self, name: &str, symbol: &Symbol) -> Result<Option<u32>, Halt> {
        let base = self.modules.named(name).ok_or(state("読み込んでいない DLL の export"))?.base;
        Ok(at(base, symbol))
    }

    fn guest_entry(&mut self, _: &str, symbol: &Symbol) -> Result<Option<u32>, Halt> {
        Ok((*symbol == Symbol::Name("F4".to_owned())).then_some(INSIDE))
    }

    fn wide_entry(&mut self, _: &str, _: &str) -> Result<u32, Halt> {
        Err(state("32 ビットのプロセスが x64 の入口を求めた"))
    }

    fn gate(&mut self, _: &str, symbol: &Symbol) -> Result<u32, Halt> {
        at(GATES, symbol).ok_or(state("表に無い入口"))
    }

    fn numbered(&self, _: &str, ordinal: u16) -> bool {
        ordinal == 3
    }

    fn number_name(&self, _: &str, ordinal: u16) -> String {
        format!("#{ordinal}")
    }

    fn exported(&self, stem: &str, name: &str) -> Option<bool> {
        (stem != "user32").then(|| ["F1", "F2"].contains(&name))
    }

    fn exported_wide(&self, _: &str, _: &str) -> Option<bool> {
        None
    }

    fn by_ordinal(&self, stem: &str, ordinal: u16) -> Option<Exported> {
        (stem != "user32").then_some(match ordinal {
            1 => Exported::Named("F1"),
            2 => Exported::Nameless,
            _ => Exported::Absent,
        })
    }
}
