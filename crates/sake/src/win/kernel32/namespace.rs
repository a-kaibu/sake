//! 名前つきのオブジェクトの処理 ([`sake_kernel32_core::sync::named`]) の触る所を、呼び出しの文脈にする。

use kome::{ObjectId, Resource, SignalMode, SignalSpec};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::rights::Rights;
use sake_kernel32_core::handles::{Handle, Handles};
pub use sake_kernel32_core::sync::named::Namespace;
use sake_kernel32_core::sync::named;
use sake_kernel32_core::sync::named::{Name, NameAt};
use sake_kernel32_core::sync::{MutexKey, Objects, Shared};
use sake_kernel32_core::wait::mutex::Mutex;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::kernel32::cycles::Grid;
use crate::win::kernel32::needs::{self, id_of};
use crate::win::kernel32::vm::ended;
use crate::win::kernel32::waitable::{Waitable, attached};
use crate::win::kernel32::sync::Criticals;
use crate::win::kernel32::Kernel32;
use crate::win::step::stopped;

/// 呼び出しの文脈を、名前つきのオブジェクトの処理の触る所にする。
pub fn namespace<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Namespace {
    ctx
}

/// 名前の引数を読む ([`named::read_name`])。
///
/// # Errors
/// 読めない名前、長すぎる名前、UTF-16 にできない名前は `Unsupported`。
pub fn read(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: NameAt) -> Result<Name, End> {
    let code_page = ctx.core().code_page;
    named::read_name(Namespace::guest(ctx), name, code_page).map_err(|halt| ended(api, halt))
}

/// もう一つのハンドル ([`named::another`])。
///
/// # Errors
/// 処理の止まる訳を、関数 `api` の止まり方にする。
pub fn another(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, shared: Shared, rights: Rights) -> Result<Option<Handle>, End> {
    named::another(ctx, shared, rights).map_err(|halt| ended(api, halt))
}

/// 閉じたハンドルの指していたオブジェクトを閉じる ([`named::close`])。
///
/// # Errors
/// 処理の止まる訳を、`CloseHandle` の止まり方にする。
pub fn close(ctx: &mut Ctx<'_, '_, Kernel32>, shared: Shared) -> Result<(), End> {
    named::close(ctx, shared).map_err(|halt| ended("CloseHandle", halt))
}

impl Namespace for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn handles(&mut self) -> &mut Handles {
        &mut self.parts().1.handles
    }

    fn objects(&mut self) -> &mut Objects {
        &mut self.dll_mut().objects
    }

    fn create_signal(&mut self, mode: SignalMode, most: u64, start: u64) -> Result<Option<ObjectId>, Halt> {
        let process = self.process();
        let spec = SignalSpec::new(mode, most).starting_at(start);
        Ok(or_limit(self.env().kernel.create_object(process, spec)).map_err(stopped)?.ok())
    }

    fn make_mutex(&mut self, held: bool) -> Result<Option<MutexKey>, Halt> {
        let owner = if held { Some(id_of(self, self.thread()).map_err(stopped)?) } else { None };
        let Some(signal) = self.create_signal(SignalMode::Consume, 1, u64::from(owner.is_none()))? else { return Ok(None) };
        let Some(key) = self.dll_mut().mutexes.add(Mutex::new(signal, owner)) else {
            Namespace::release(self, signal)?;
            return Err(Halt::Exhausted(Resource::HostMemory));
        };
        Ok(Some(key))
    }

    fn make_timer(&mut self, mode: SignalMode, fine: bool) -> Result<Option<ObjectId>, Halt> {
        let Some(object) = self.create_signal(mode, 1, 0)? else { return Ok(None) };
        let owner = self.process();
        let Some(timer) = attached(&mut *self.env().kernel, owner, object).map_err(stopped)? else {
            Namespace::release(self, object)?;
            return Ok(None);
        };
        let grid = if fine { Grid::Fine } else { Grid::Interrupts };
        self.dll_mut().waitables.table.insert(object, Waitable { timer, owner, at: None, grid, routine: None });
        Ok(Some(object))
    }

    fn mutex_signal(&mut self, key: MutexKey) -> Result<ObjectId, Halt> {
        Ok(self.dll().mutexes.get(key).ok_or(Halt::Broken(sake_core::end::Broken::State("mutex のハンドルに状態が無い")))?.signal())
    }

    fn retain(&mut self, signal: ObjectId) -> Result<bool, Halt> {
        let process = self.process();
        Ok(or_limit(self.env().kernel.retain_object(process, signal)).map_err(stopped)?.is_ok())
    }

    fn release(&mut self, signal: ObjectId) -> Result<(), Halt> {
        Criticals::release(self, signal)
    }

    fn forget(&mut self, shared: Shared) -> Result<(), Halt> {
        match shared {
            Shared::Mutex(key) => {
                let signal = self.mutex_signal(key)?;
                if needs::awaited(self, signal) {
                    return Err(Halt::Refused(crate::win::cases::Kernel32Case::CloseWaitedMutex.into()));
                }
                self.dll_mut().mutexes.remove(key);
            }
            Shared::Timer(object) => needs::forget_waitable(self, object).map_err(stopped)?,
            Shared::Event(_) | Shared::Semaphore(_) | Shared::Section(_) | Shared::Resource(_) => {}
        }
        Ok(())
    }
}
