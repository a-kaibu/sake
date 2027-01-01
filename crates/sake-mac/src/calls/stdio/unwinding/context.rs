//! personality と後始末が枠の控えを読み書きする関数。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_unwind::{CONTEXT, Context};
use sake_process::input::Input;

use crate::calls::{Service, Stop};
use crate::end::Case;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `_Unwind_GetGR(context, index)`。
    pub(super) fn unwind_register(&mut self, context: u64, index: u64) -> Result<u64, Stop> {
        let context = self.context(context)?;
        let register = usize::try_from(index).ok().and_then(|at| context.registers.general.get(at).copied());
        register.ok_or(Stop::Unmeasured(Case::Unwind))
    }

    /// `_Unwind_SetGR(context, index, value)`。
    pub(super) fn unwind_set_register(&mut self, at: u64, index: u64, value: u64) -> Result<u64, Stop> {
        let mut context = self.context(at)?;
        let register = usize::try_from(index).ok().and_then(|index| context.registers.general.get_mut(index));
        *register.ok_or(Stop::Unmeasured(Case::Unwind))? = value;
        self.put_context(at, &context)?;
        Ok(0)
    }

    /// `_Unwind_GetIP(context)`。
    pub(super) fn unwind_ip(&mut self, context: u64) -> Result<u64, Stop> {
        Ok(self.context(context)?.registers.ip)
    }

    /// `_Unwind_GetIPInfo(context, before)`。
    pub(super) fn unwind_ip_info(&mut self, context: u64, before: u64) -> Result<u64, Stop> {
        let ip = self.unwind_ip(context)?;
        // (呼び出しの枠はシグナルの枠ではないので 0)
        self.give(before, &0_u32.to_le_bytes())?;
        Ok(ip)
    }

    /// `_Unwind_SetIP(context, ip)`。
    pub(super) fn unwind_set_ip(&mut self, at: u64, ip: u64) -> Result<u64, Stop> {
        let mut context = self.context(at)?;
        context.registers.ip = ip;
        self.put_context(at, &context)?;
        Ok(0)
    }

    /// `_Unwind_GetCFA(context)`。
    pub(super) fn unwind_cfa(&mut self, context: u64) -> Result<u64, Stop> {
        let [_, _, _, _, _, _, _, rsp, ..] = self.context(context)?.registers.general;
        Ok(rsp)
    }

    /// `_Unwind_GetRegionStart(context)`。
    pub(super) fn unwind_region_start(&mut self, context: u64) -> Result<u64, Stop> {
        Ok(self.context(context)?.start)
    }

    /// `_Unwind_GetLanguageSpecificData(context)`。
    pub(super) fn unwind_lsda(&mut self, context: u64) -> Result<u64, Stop> {
        Ok(self.context(context)?.lsda)
    }

    pub(super) fn context(&mut self, at: u64) -> Result<Context, Stop> {
        let data = self.take(at, CONTEXT)?;
        data.first_chunk().map(Context::read).ok_or(Stop::Unmeasured(Case::Address))
    }

    pub(super) fn put_context(&mut self, at: u64, context: &Context) -> Result<(), Stop> {
        self.give(at, &context.bytes()).map(drop)
    }
}
