//! 置き場所の大きさを答えるシステムコール。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{AttachedVolume, Attachment, BuiltPart, Counts, Holder, MountFlags, MountList, Mounted, Path};
use sake_guestmem::region::Region;
use sake_linux_core::volume::{self, Mount, Record, Unlisted, Volume};

use crate::abi::Abi;
use crate::calls::files::{AT_CURRENT, failure, start};
use crate::calls::{Address, Service};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// ファイルの層の所を、Linux の所にする。
pub(crate) const fn mount(mounted: Mounted) -> Mount {
    match mounted {
        Mounted::Root => Mount::Root,
        Mounted::Processes => Mount::Processes,
        Mounted::Devices => Mount::Devices,
        Mounted::System => Mount::System,
        Mounted::Shared => Mount::Shared,
        Mounted::Pipes => Mount::Pipes,
        Mounted::Sockets => Mount::Sockets,
        Mounted::Anonymous => Mount::Anonymous,
        Mounted::Namespaces => Mount::Namespaces,
        Mounted::Temporary(number) => Mount::Temporary(number),
    }
}

/// ファイルの層の繋ぎの旗を、Linux の設定にする。
const fn settings(flags: MountFlags) -> volume::Settings {
    let MountFlags { nosuid, nodev, noexec, read_only } = flags;
    volume::Settings { read_only, nosuid, nodev, noexec }
}

/// 開いたものを持つ繋ぎの、`fdinfo` の番号。
pub(crate) const fn mount_number(holder: Holder) -> u32 {
    match holder {
        Holder::Listed(id) => volume::listed_number(id),
        Holder::Pipes => Unlisted::Pipes.number(),
        Holder::Sockets => Unlisted::Sockets.number(),
        Holder::Anonymous => Unlisted::Anonymous.number(),
        Holder::Namespaces => Unlisted::Namespaces.number(),
    }
}

/// ファイルの層の大きさを、欄に書く値にする。
const fn measured(counts: Counts) -> Volume {
    let Counts { mounted, blocks, free, files, free_files, flags } = counts;
    Volume { mount: mount(mounted), blocks, free, files, free_files, settings: settings(flags) }
}

/// 繋がっている所の並びを `list` の形で。`root` は根の木の大きさ。
pub(crate) fn listed(list: MountList, root: Counts, attached: &[Attachment]) -> Vec<u8> {
    let room = volume::Room { blocks: root.blocks, files: root.files };
    let attached: Vec<volume::Added<'_>> = attached.iter().map(added).collect();
    match list {
        MountList::Table => volume::mounts(room, &attached),
        MountList::Info => volume::mount_info(room, &attached),
    }
}

/// ファイルの層の繋ぎを、並びの一行にする。
fn added(attachment: &Attachment) -> volume::Added<'_> {
    let &Attachment { id, under, ref point, volume: ref attached, ref root, flags } = attachment;
    let contents = match *attached {
        AttachedVolume::Temporary { instance, ref source, mode, owner } => volume::Contents::Temporary { instance, source, mode, user: owner.user, group: owner.group },
        AttachedVolume::Built(part) => volume::Contents::Built(builtin(part)),
    };
    volume::Added { id, under, contents, root, point, settings: settings(flags) }
}

/// 起動のときからある所を繋いだものの行。
const fn builtin(part: BuiltPart) -> volume::Builtin {
    match part {
        BuiltPart::Root => volume::Builtin::Root,
        BuiltPart::System => volume::Builtin::System,
        BuiltPart::Processes => volume::Builtin::Processes,
        BuiltPart::Devices => volume::Builtin::Devices,
        BuiltPart::Shared => volume::Builtin::Shared,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// statfs(2)。
    ///
    /// # 契約
    /// - 拒む: 名前に触れられないか、無いか、たどれないか、欄に収まらないか、書けなければその理由
    /// - 後: `out` に所の大きさ @test(files_match_linux)
    pub(super) fn volume(&mut self, name: Address, out: Address) -> Result<u64, Failure> {
        let record = match self.abi {
            Abi::I386 => Record::Narrow,
            Abi::Arm64 | Abi::X64 => Record::Long,
        };
        self.named_volume(name, out, record)
    }

    /// statfs64(2)。`size` は構造体のバイト数。
    ///
    /// # 契約
    /// - 拒む: `size` が構造体の大きさでなければ EINVAL、他は [`Service::volume`] と同じ
    /// - 後: `out` に所の大きさ @test(files_match_linux)
    pub(super) fn volume_sized(&mut self, name: Address, size: u64, out: Address) -> Result<u64, Failure> {
        sized(size)?;
        self.named_volume(name, out, Record::Wide)
    }

    /// fstatfs(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、欄に収まらないか、書けなければその理由
    /// - 後: `out` に所の大きさ @test(files_match_linux)
    pub(super) fn volume_open(&mut self, fd: i32, out: Address) -> Result<u64, Failure> {
        let record = match self.abi {
            Abi::I386 => Record::Narrow,
            Abi::Arm64 | Abi::X64 => Record::Long,
        };
        let counts = self.disk.files.volume_open(fd).map_err(failure)?;
        self.write_volume(counts, out, record)
    }

    /// fstatfs64(2)。
    ///
    /// # 契約
    /// - 拒む: `size` が構造体の大きさでなければ EINVAL、他は [`Service::volume_open`] と同じ
    /// - 後: `out` に所の大きさ @test(files_match_linux)
    pub(super) fn volume_open_sized(&mut self, fd: i32, size: u64, out: Address) -> Result<u64, Failure> {
        sized(size)?;
        let counts = self.disk.files.volume_open(fd).map_err(failure)?;
        self.write_volume(counts, out, Record::Wide)
    }

    /// fsync(2)・fdatasync(2)。内容は記憶の中にあるので、残すためにすることは無い。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、パイプ・装置・`/proc` の下なら EINVAL
    /// - 後: 0 @test(files_match_linux) @test(processes_behave_like_linux)
    pub(super) fn flush(&self, fd: i32) -> Result<u64, Failure> {
        if self.disk.files.flushes(fd).map_err(failure)? { Ok(0) } else { Err(Errno::Invalid.into()) }
    }

    /// syncfs(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF
    /// - 後: 0 @test(processes_behave_like_linux)
    pub(super) fn flush_volume(&self, fd: i32) -> Result<u64, Failure> {
        self.disk.files.opened(fd).map_err(failure)?;
        Ok(0)
    }

    fn named_volume(&mut self, name: Address, out: Address, record: Record) -> Result<u64, Failure> {
        let name = self.name_or_empty(name, 0)?;
        let counts = self.disk.files.volume(Path { from: start(AT_CURRENT), name: &name }).map_err(failure)?;
        self.write_volume(counts, out, record)
    }

    fn write_volume(&mut self, counts: Counts, out: Address, record: Record) -> Result<u64, Failure> {
        let bytes = volume::record(measured(counts), record).map_err(Failure::from)?;
        if self.memory.copy_out(out, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }
}

/// statfs64 の大きさの引数を確かめる。
fn sized(size: u64) -> Result<(), Errno> {
    if usize::try_from(size) == Ok(Record::Wide.size()) { Ok(()) } else { Err(Errno::Invalid) }
}
