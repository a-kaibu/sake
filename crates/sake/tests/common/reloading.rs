//! 実行の途中で何度も、葉の DLL の状態を保存して読み直すもの。保存に書き落とした状態があれば、その後の実行が変わる。

use core::any::Any;

use kome::ProcessId;
use sake::win::api::Dll;
use sake::win::leaf::{Leaves, Lender, Shelf};
use sake_save::{read_with, write};
use sake_windows::{All, SHELF};

/// 貸した回数が 2 の冪になるたびに、保存して読み直したものと入れ替わる、葉の DLL の状態。
#[derive(Debug, Default)]
pub struct Reloading {
    all: All,
    lent: u32,
}

impl Reloading {
    /// 一度貸す。
    fn turn(&mut self) -> &mut All {
        self.lent = self.lent.wrapping_add(1);
        if self.lent.is_power_of_two() {
            let saved = write(&self.all);
            let loaded = read_with::<All>(&saved, &[&SHELF]);
            assert_eq!(loaded.as_ref().map(|all| write(all) == saved), Ok(true), "読み直した状態は同じ保存になる");
            if let Ok(all) = loaded {
                self.all = all;
            }
        }
        &mut self.all
    }
}

impl Lender for Reloading {
    fn lend(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any> {
        self.turn().lend(process, dll)
    }

    fn lend_two(&mut self, process: ProcessId, dlls: (Dll, Dll)) -> Option<(&mut dyn Any, &mut dyn Any)> {
        self.turn().lend_two(process, dlls)
    }

    fn forget(&mut self, process: ProcessId) {
        self.turn().forget(process);
    }
}

impl Leaves for Reloading {
    fn shelf(&self) -> Shelf {
        self.all.shelf()
    }

    fn build(&self) -> &'static str {
        self.all.build()
    }
}
