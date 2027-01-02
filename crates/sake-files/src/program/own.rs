//! `/proc/<番号>` の中の、ディレクトリでないもの。置くのも除くのも、この一覧から。

use crate::processes::Process;
use crate::tree::{Fixed, IdFile, Magic, MountList, NewBody, RIGHTS, Told};

use super::{MEMORY_RIGHTS, SECRET_RIGHTS, SETTING_RIGHTS, TOLD_RIGHTS};

/// 内容がスレッド `told_of` のもので、リンクがプロセス `process` を指す、名前・中身・権限の一覧。
/// (並びは付けたのが新しい順なので、Linux の順と逆に置く)
pub(super) const fn own_files(told_of: Process, process: Process) -> [(&'static [u8], NewBody, u16); 25] {
    [
        (b"mountinfo", NewBody::Told(Told::Mounts(told_of, MountList::Info)), TOLD_RIGHTS),
        (b"mounts", NewBody::Told(Told::Mounts(told_of, MountList::Table)), TOLD_RIGHTS),
        (b"exe", NewBody::Magic(Magic::Program(process)), RIGHTS),
        (b"root", NewBody::Magic(Magic::Root(process)), RIGHTS),
        (b"cwd", NewBody::Magic(Magic::Place(process)), RIGHTS),
        (b"mem", NewBody::Told(Told::AddressSpace(told_of)), MEMORY_RIGHTS),
        (b"maps", NewBody::Told(Told::Maps(told_of)), TOLD_RIGHTS),
        (b"smaps", NewBody::Told(Told::Smaps(told_of)), TOLD_RIGHTS),
        (b"coredump_filter", NewBody::Told(Told::CoreFilter(told_of)), SETTING_RIGHTS),
        (b"statm", NewBody::Told(Told::Sizes(told_of)), TOLD_RIGHTS),
        (b"cgroup", NewBody::Told(Told::Fixed(Fixed::ControlGroups)), TOLD_RIGHTS),
        (b"loginuid", NewBody::Told(Told::Fixed(Fixed::LoginUid)), SETTING_RIGHTS),
        (b"stat", NewBody::Told(Told::Status(told_of)), TOLD_RIGHTS),
        (b"cmdline", NewBody::Told(Told::Arguments(told_of)), TOLD_RIGHTS),
        (b"comm", NewBody::Told(Told::Name(told_of)), SETTING_RIGHTS),
        (b"uid_map", NewBody::Told(Told::IdMap(told_of, IdFile::Users)), SETTING_RIGHTS),
        (b"gid_map", NewBody::Told(Told::IdMap(told_of, IdFile::Groups)), SETTING_RIGHTS),
        (b"setgroups", NewBody::Told(Told::IdMap(told_of, IdFile::Setgroups)), SETTING_RIGHTS),
        (b"timens_offsets", NewBody::Told(Told::TimeOffsets(told_of)), SETTING_RIGHTS),
        (b"sessionid", NewBody::Told(Told::Fixed(Fixed::LoginUid)), TOLD_RIGHTS),
        (b"personality", NewBody::Told(Told::Personality(told_of)), SECRET_RIGHTS),
        (b"limits", NewBody::Told(Told::Limits(told_of)), TOLD_RIGHTS),
        (b"status", NewBody::Told(Told::Report(told_of)), TOLD_RIGHTS),
        (b"environ", NewBody::Told(Told::Environment(told_of)), SECRET_RIGHTS),
        (b"auxv", NewBody::Told(Told::AuxiliaryVector(told_of)), SECRET_RIGHTS),
    ]
}
