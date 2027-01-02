//! 資源の関数の処理 ([`sake_kernel32_core::resources`]) の触る所を、呼び出しの文脈にする。

use sake_winapi::encoding::Encoding;
use kome::ProcessId;
use sake_cpu::exec::MemFault;
use sake_kernel32_core::codepage::CodePage;
pub use sake_kernel32_core::resources::calls::{Found, Images, Modules, NotModule};
pub use sake_kernel32_core::resources::names::Hash;
use sake_kernel32_core::resources::names::key_at;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::end::End;
use crate::pe::{Key, Resources};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::vm::ended;
use crate::win::{Core, Env};

/// 呼び出しの文脈を、資源の関数の触る所にする。
pub fn modules<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Modules {
    ctx
}

impl Images for Core {
    fn image_base(&self) -> u32 {
        self.image_base
    }

    fn code_page(&self) -> CodePage {
        self.code_page
    }

    fn resources_of(&self, module: u32) -> Result<Option<&Resources>, NotModule> {
        Core::resources_of(self, module)
    }
}

impl Images for Ctx<'_, '_, Kernel32> {
    fn image_base(&self) -> u32 {
        self.core().image_base
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn resources_of(&self, module: u32) -> Result<Option<&Resources>, NotModule> {
        Images::resources_of(self.core(), module)
    }
}

impl Modules for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}

/// 名前の引数の鍵 ([`sake_kernel32_core::resources::names::key_at`])。読めない番地はその失敗で返す。
///
/// # Errors
/// 扱わない名前は扱わない使い方。
pub fn caught_key(process: ProcessId, env: &mut Env<'_>, api: &'static str, given: (Encoding, u32), hash: Hash) -> Result<Result<Key, MemFault>, End> {
    match key_at(Guest::new(env, process), given, hash) {
        Ok(key) => Ok(Ok(key)),
        Err(Halt::Fault(fault)) => Ok(Err(fault)),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => Err(ended(api, other)),
    }
}

/// 呼び出しの中の名前の引数の鍵。読めなければ ERROR_INVALID_PARAMETER で 0 を返す答え。
///
/// # Errors
/// 扱わない名前は扱わない使い方。
pub fn read_key(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, width: Encoding, given: u32) -> Result<Result<Key, crate::win::Reply>, End> {
    Ok(match caught_key(ctx.process(), ctx.env(), api, (width, given), Hash::Number)? {
        Ok(key) => Ok(key),
        Err(MemFault { .. }) => Err(ctx.fail(WinError::INVALID_PARAMETER, 0)?),
    })
}
