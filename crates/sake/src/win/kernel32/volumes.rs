//! ドライブと volume の処理 ([`sake_winfiles::volume`]) の触る所を、呼び出しの文脈にする。

use sake_winapi::step::Halt;
pub use sake_winfiles::volume::{
    Chars, Volumes, get_disk_free_space_a, get_disk_free_space_ex_a, get_disk_free_space_ex_w, get_disk_free_space_w, get_drive_type_a, get_drive_type_w, get_logical_drive_strings_a, get_logical_drive_strings_w, get_logical_drives, get_volume_information_a,
    get_volume_information_w,
};

use crate::host::HostPath;
use crate::win::ctx::{Ctx, DllState};
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::look::{Kind, kind_of};
use crate::win::kernel32::path::Ending;

/// 呼び出しの文脈を、ドライブと volume の処理の触る所にする。
pub fn volumes<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Volumes {
    ctx
}

impl<D: DllState> Volumes for Ctx<'_, '_, D> {
    fn kind_of(&mut self, path: &HostPath, ending: Ending) -> Result<Result<Kind, WinError>, Halt> {
        kind_of(&mut self.base(), path, ending)
    }
}
