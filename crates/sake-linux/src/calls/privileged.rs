//! 特権の要る呼び出し。特権の無い利用者は、Linux が確かめる順に引数を確かめてから断る。

use sake_files::Links;
use sake_core::host::{Clock, Console, Control};
use sake_files::Path;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uts::Field;
use sake_linux_core::privileged::{Privileged, Unshared, swap_flags, unmount_follows, unshared, drops_undo};

use super::{Failure, Service, low32};
use crate::calls::files::failure;
use crate::calls::time::since_1970;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;

/// `mount` の型と元の文字列の、終わりの 0 を含むバイト数の上限 (ページ)。
const MOUNT_TEXT: usize = 4096;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 特権の要る呼び出し `wanted`。
    ///
    /// # 契約
    /// - 拒む: 引数の誤りはその errno、他は EPERM。特権のある利用者なら扱わない使い方
    /// - 後: 成功するのは、`chroot` と `unshare` だけ @test(processes_behave_like_linux)
    pub(super) fn privileged(&mut self, wanted: Privileged, request: &super::Request) -> Result<u64, Failure> {
        let [first, second, third, _, fifth, _] = request.arguments;
        if self.identity().superuser() {
            return Err(Failure::Unsupported(Case::Administration));
        }
        match wanted {
            Privileged::ChangeRoot => {
                let name = self.name_at(first)?;
                let allowed = self.owns_current();
                self.disk.files.change_root(Path::here(&name), allowed).map_err(failure)?;
                return Ok(0);
            }
            Privileged::Mount => {
                // (型、元、設定の順に写してから、置く先をたどる)
                for at in [third, first] {
                    if at != 0 && self.text_at(at, MOUNT_TEXT)?.is_none() {
                        return Err(Errno::Invalid.into());
                    }
                }
                if fifth != 0 {
                    let mut first_byte = [0; 1];
                    if self.memory.copy_in(fifth, &mut first_byte)? == 0 {
                        return Err(Errno::BadAddress.into());
                    }
                }
                let name = self.name_at(second)?;
                self.disk.files.stat(Path::here(&name), Links::Follow).map_err(failure)?;
            }
            Privileged::Unmount => {
                let name = self.name_at(first)?;
                self.disk.files.stat(Path::here(&name), Links::Follow).map_err(failure)?;
            }
            Privileged::UnmountWith => {
                let follow = if unmount_follows(low32(second))? { Links::Follow } else { Links::Keep };
                let name = self.name_at(first)?;
                self.disk.files.stat(Path::here(&name), follow).map_err(failure)?;
            }
            Privileged::SwapOn => swap_flags(low32(second))?,
            Privileged::Unshare => {
                let answer = match unshared(low32(first)) {
                    Unshared::Done => 0,
                    Unshared::Refused(Errno::NotPermitted) if self.capable() => return Err(Failure::Unsupported(Case::Administration)),
                    Unshared::Refused(error) => return Err(error.into()),
                    Unshared::New(wanted) => self.unshare_namespaces(wanted)?,
                };
                // (他のスレッドがあれば、並びはそのスレッドに残る)
                if self.sole && drops_undo(low32(first)) {
                    let now = since_1970(self.host.wall()).seconds;
                    self.ipc.exit_semaphores(self.process.number(), now);
                }
                return Ok(answer);
            }
            Privileged::HostName => return self.set_host_name(Field::Node, first, low32(second)),
            Privileged::DomainName => return self.set_host_name(Field::Domain, first, low32(second)),
            Privileged::PivotRoot | Privileged::SwapOff | Privileged::Reboot | Privileged::InitModule | Privileged::DeleteModule => {}
        }
        Err(Errno::NotPermitted.into())
    }
}
