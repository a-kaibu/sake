//! アトムの関数の処理 ([`sake_kernel32_core::atoms::calls`]) の触る所を、呼び出しの文脈にする。

use sake_core::end::Broken;
use sake_kernel32_core::atoms::Atoms;
pub use sake_kernel32_core::atoms::calls::Desk;
use sake_kernel32_core::atoms::calls::Scope;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::end::{End, Unsupported};
use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs};

/// 表の行が処理の関数に渡す状態。
pub fn desk<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Desk {
    ctx
}

/// 読み込んだモジュールを調べる途中の終わりを、処理の関数の止まり方にする。
fn halt(end: End) -> Halt {
    match end {
        End::Unsupported(Unsupported::Api { case, .. }) => Halt::Refused(case),
        End::Limit(resource) => Halt::Exhausted(resource),
        End::Broken(broken) => Halt::Broken(broken),
        End::Exited { .. } | End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Host(_) => {
            Halt::Broken(Broken::State("モジュールを調べる途中が、障害でも上限でもない訳で終わった"))
        }
    }
}

impl Desk for Ctx<'_, '_, Kernel32> {
    fn table(&mut self, scope: Scope) -> &mut Atoms {
        let dll = self.dll_mut();
        match scope {
            Scope::Local => &mut dll.local_atoms,
            Scope::Global => &mut dll.atoms,
        }
    }

    fn connected(&mut self) -> Result<bool, Halt> {
        Ok(needs::module_named(self, "GlobalFindAtomW", "user32.dll").map_err(halt)?.is_some())
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}
