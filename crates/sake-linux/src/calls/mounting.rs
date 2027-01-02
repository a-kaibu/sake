//! `mount` と `umount2` と `pivot_root`。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Detaching, Links, MountFlags, Path, Recursion, Temporary};
use sake_guestmem::region::Region;
use sake_linux_core::mounting::{self, Declined, Detach, Wanted};
use sake_linux_core::userns::places::Place;
use sake_linux_core::userns::places::Asker;
use sake_linux_core::volume;
use sake_num::{Absent, OrAbsent as _};

use crate::calls::files::failure;
use crate::calls::{Address, Service};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// `mount` の文字列の引数の長さの上限 (ページ)。
const MOUNT_TEXT: usize = 4096;

fn declined(declined: Declined) -> Failure {
    match declined {
        Declined::Errno(errno) => errno.into(),
        Declined::Unsupported => Failure::Unsupported(Case::Administration),
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 今の繋いだ所の名前空間で、繋ぎを変える権限があるか。
    fn may_mount(&self) -> Result<(), Errno> {
        let process = self.process.number();
        let owner = self.disk.mounts.number(process).and_then(|number| self.disk.mounts.owner_numbered(number));
        let asker = Asker { process, user: self.effective().user };
        if self.disk.users.capable_in(asker, owner.absent(Absent::NotFound, Place::INITIAL)) { Ok(()) } else { Err(Errno::NotPermitted) }
    }

    /// 文字列の引数。0 は無し。
    fn mount_text(&mut self, at: Address) -> Result<Option<Vec<u8>>, Failure> {
        if at == 0 {
            return Ok(None);
        }
        Ok(Some(self.text_at(at, MOUNT_TEXT)?.ok_or(Errno::Invalid)?))
    }

    /// mount(2)。引数は順に、元、先、種類、旗、設定。
    ///
    /// # 契約
    /// - 拒む: 名前が引けなければその理由、権限が無ければ EPERM、他は [`mounting::wanted`] と [`mounting::temporary`] の通り
    /// - 後: 新しい tmpfs が繋がるか、在る所が置く先にも繋がる @test(namespaces_look_like_linux)
    pub(super) fn mount(&mut self, [source, target, kind, flags, data]: [u64; 5]) -> Result<u64, Failure> {
        // (型、元、設定の順に写してから、置く先をたどる)
        let kind = self.mount_text(kind)?;
        let source = self.mount_text(source)?;
        let mut options = Vec::new();
        if data != 0 {
            let mut page = vec![0; MOUNT_TEXT];
            let copied = self.memory.copy_in(data, &mut page)?;
            if copied == 0 {
                return Err(Errno::BadAddress.into());
            }
            options = page.into_iter().take(copied).take_while(|&byte| byte != 0).collect();
        }
        let name = self.name_at(target)?;
        self.disk.files.stat(Path::here(&name), Links::Follow).map_err(failure)?;
        self.may_mount()?;
        let (nosuid, nodev, noexec) = match mounting::wanted(super::low32(flags)).map_err(declined)? {
            Wanted::Isolate => {
                return if self.disk.files.is_mount_root(Path::here(&name)).map_err(failure)? { Ok(0) } else { Err(Errno::Invalid.into()) };
            }
            Wanted::Bind { recursive } => return self.bind_over(source.as_deref(), &name, if recursive { Recursion::Recursive } else { Recursion::Single }),
            Wanted::Remount(settings) => {
                let volume::Settings { read_only, nosuid, nodev, noexec } = settings;
                self.disk.files.remount(Path::here(&name), MountFlags { nosuid, nodev, noexec, read_only }).map_err(failure)?;
                return Ok(0);
            }
            Wanted::New { nosuid, nodev, noexec } => (nosuid, nodev, noexec),
        };
        mounting::temporary(kind.as_deref()).map_err(declined)?;
        let mode = mounting::root_mode(&options).map_err(declined)?;
        let identity = self.identity();
        // (Linux は、番号の対応の無い利用者が繋いだ所に作るものを EOVERFLOW で断る。その所の持ち主の名前空間は持たないので、繋がない)
        let view = self.disk.users.view(self.process.number());
        if view.users.inside(identity.user).is_none() || view.groups.inside(identity.group).is_none() {
            return Err(Failure::Unsupported(Case::Administration));
        }
        let temporary = Temporary { owner: sake_files::Identity { user: identity.user.number(), group: identity.group.number() }, mode, flags: MountFlags { nosuid, nodev, noexec, read_only: false } };
        let source = source.absent(Absent::Omitted, Vec::new());
        self.disk.files.mount_temporary(Path::here(&name), &source, temporary).map_err(failure)?;
        Ok(0)
    }

    /// `source` の指すものを `target` にも繋ぐ (`MS_BIND`)。
    fn bind_over(&mut self, source: Option<&[u8]>, target: &[u8], recursion: Recursion) -> Result<u64, Failure> {
        let source = source.filter(|source| !source.is_empty()).ok_or(Errno::Invalid)?;
        self.disk.files.bind_mount(Path::here(source), Path::here(target), recursion).map_err(failure)?;
        Ok(0)
    }

    /// `pivot_root(2)`。引数は順に、新しい根、今の根を移す先。
    ///
    /// # 契約
    /// - 拒む: 権限が無ければ EPERM (名前より先。版 6.8)、名前が引けなければその理由、他は [`sake_files::Files::pivot_root`] の通り
    /// - 後: 名前空間の根が替わる @test(namespaces_look_like_linux)
    pub(super) fn pivot_root(&mut self, new: u64, old: u64) -> Result<u64, Failure> {
        self.may_mount()?;
        let new = self.name_at(new)?;
        self.disk.files.stat(Path::here(&new), Links::Follow).map_err(failure)?;
        let old = self.name_at(old)?;
        self.disk.files.pivot_root(Path::here(&new), Path::here(&old)).map_err(failure)?;
        Ok(0)
    }

    /// umount(2) と umount2(2)。`flags` は [`sake_linux_core::privileged::unmount_follows`] で確かめた旗。
    ///
    /// # 契約
    /// - 拒む: 名前が引けなければその理由、権限が無ければ EPERM、繋いだ所の根でなければ EINVAL、使う者が居れば EBUSY
    /// - 後: 繋いだ所が外れる @test(namespaces_look_like_linux)
    pub(super) fn unmount(&mut self, target: u64, flags: u32, links: Links) -> Result<u64, Failure> {
        let name = self.name_at(target)?;
        self.disk.files.stat(Path::here(&name), links).map_err(failure)?;
        self.may_mount()?;
        let detaching = match mounting::detach(flags).map_err(declined)? {
            Detach::Idle => Detaching::Idle,
            Detach::Lazy => Detaching::Lazy,
        };
        self.disk.files.unmount(Path::here(&name), links, detaching).map_err(failure)?;
        Ok(0)
    }
}
