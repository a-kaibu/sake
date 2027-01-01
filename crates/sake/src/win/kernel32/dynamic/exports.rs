//! export の番地を引く決まり ([`Exports`]) に、プロセスの像と入口の表を貸す。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::names::module_file;
use sake_pe::Symbol;
use sake_winapi::step::Halt;
use sake_winload::finding::procs::{Exported, Exports};

use crate::end::{End, Unsupported};
use crate::win::api::{Api, Dll, nameless_or_number};
use crate::win::ctx::Ctx;
use crate::win::exports::{by_ordinal, exported, exported_wide};
use crate::win::gates::GateTarget;
use crate::win::kernel32::Kernel32;
use crate::win::leaf::Shelf;
use crate::win::step::stopped;

/// 番地を引けなかった訳。
fn unentered(end: End) -> Halt {
    match end {
        End::Unsupported(Unsupported::TooManyImports) => Halt::Refused(Kernel32Case::TooManyEntries.into()),
        End::Unsupported(Unsupported::Forward(_) | Unsupported::MissingExport { .. }) => Halt::Refused(Kernel32Case::UnresolvedForward.into()),
        End::Unsupported(_) | End::Limit(_) | End::Broken(_) | End::Exited { .. } | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Host(_) => stopped(end),
    }
}

/// 表の DLL `stem` の関数 `symbol`。kernelbase の関数は kernel32 の表の同じ名前の関数 (kernel32 の export は kernelbase へ回す)。
fn api(leaves: Shelf, stem: &str, symbol: &Symbol) -> Option<&'static Api> {
    let dll = match symbol {
        Symbol::Name(_) if stem == "kernelbase" => Dll::Kernel32,
        Symbol::Name(_) | Symbol::Ordinal(_) => Dll::named(stem)?,
    };
    leaves.find_symbol(dll, symbol)
}

impl Exports for Ctx<'_, '_, Kernel32> {
    fn exe_export(&mut self, symbol: &Symbol) -> Result<Option<u32>, Halt> {
        self.whole().0.find_image_export(symbol).map_err(unentered)
    }

    fn placed_export(&mut self, name: &str, symbol: &Symbol) -> Result<Option<u32>, Halt> {
        self.whole().0.find_export(name, symbol).map_err(unentered)
    }

    fn guest_entry(&mut self, stem: &str, symbol: &Symbol) -> Result<Option<u32>, Halt> {
        self.whole().0.guest_entry(stem, symbol).map_err(unentered)
    }

    fn wide_entry(&mut self, stem: &str, name: &str) -> Result<u32, Halt> {
        self.whole().0.wide_entry(stem, name).map_err(unentered)
    }

    fn gate(&mut self, stem: &str, symbol: &Symbol) -> Result<u32, Halt> {
        let target = match (api(self.core().leaves, stem, symbol), symbol) {
            (Some(api), _) => GateTarget::Api(api),
            (None, Symbol::Name(name)) => GateTarget::Missing { module: module_file(stem), symbol: name.clone() },
            (None, Symbol::Ordinal(ordinal)) => GateTarget::Missing { module: module_file(stem), symbol: format!("#{ordinal}") },
        };
        self.whole().0.gate_address(target).ok_or(Halt::Refused(Kernel32Case::TooManyEntries.into()))
    }

    fn numbered(&self, stem: &str, ordinal: u16) -> bool {
        api(self.core().leaves, stem, &Symbol::Ordinal(ordinal)).is_some()
    }

    fn number_name(&self, stem: &str, ordinal: u16) -> String {
        nameless_or_number(stem, ordinal)
    }

    fn exported(&self, stem: &str, name: &str) -> Option<bool> {
        match Dll::named(stem) {
            // 互換層だけの DLL は Windows に無く、互換層の表がそのまま export。
            Some(dll) if dll.is_hosted() => Some(self.core().leaves.find(dll, name).is_some()),
            Some(_) | None => exported(stem, name),
        }
    }

    fn exported_wide(&self, stem: &str, name: &str) -> Option<bool> {
        exported_wide(stem, name)
    }

    fn by_ordinal(&self, stem: &str, ordinal: u16) -> Option<Exported> {
        by_ordinal(stem, ordinal)
    }
}
