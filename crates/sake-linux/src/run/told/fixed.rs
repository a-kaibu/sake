//! 読む人と読むスレッドだけで内容の決まる `/proc` と `/sys` のファイル。

use sake_files::store::Store;
use sake_files::{Fixed, Identifier, InternetRow, Transport};
use sake_linux_core::system::identifier::identifier;
use sake_linux_core::userns::Global;
use sake_linux_core::{capability, inotify, limits, net, netlink, system, volume};

use super::ipclimits;
use crate::calls;
use crate::disk::Disk;
use crate::end::End;
use crate::input::Input;

/// 端末の装置の並び。sake にある端末は `/dev/tty`・`/dev/ptmx` と疑似端末だけ (行は Linux の書き方)。
const TTY_DRIVERS: &[u8] = b"/dev/tty             /dev/tty        5       0 system:/dev/tty
/dev/ptmx            /dev/ptmx       5       2 system
pty_slave            /dev/pts      136 0-1048575 pty:slave
pty_master           /dev/ptm      128 0-1048575 pty:master
";

/// スレッド `thread` の、番号 `reader` のプロセスが読むファイル `which` の内容。
pub(super) fn fixed<S: Store>(which: Fixed, disk: &Disk<S>, thread: u32, reader: u32) -> Vec<u8> {
    match which {
        Fixed::MostDescriptors => format!("{}\n", limits::MOST_DESCRIPTORS).into_bytes(),
        // (待ち受けの列は 4096 まで: `sake-files` の `listen`)
        Fixed::MostWaiting => b"4096\n".to_vec(),
        // (Linux 5.18 からの乱数の溜めは 256 ビットで、いつも満ちている)
        Fixed::Entropy | Fixed::PoolSize | Fixed::WakeupThreshold => b"256\n".to_vec(),
        Fixed::ReseedSeconds | Fixed::Swappiness => b"60\n".to_vec(),
        Fixed::Tcp => net::tcp(&rows(disk, reader, Transport::Stream)),
        Fixed::Udp => net::udp(&rows(disk, reader, Transport::Datagram)),
        Fixed::Raw => net::RAW.to_vec(),
        // (ブロック装置が一つも無ければ、本物の Linux は `partitions` の見出しも書かない)
        Fixed::Modules | Fixed::Partitions => Vec::new(),
        Fixed::Swaps => b"Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n".to_vec(),
        Fixed::Version => system::version(calls::RELEASE, calls::BUILD),
        Fixed::Filesystems => volume::filesystems(),
        // (汚れは無く、記憶の約束しすぎの方針は Linux の始めの値の 0: 目安で判断する)
        Fixed::Tainted | Fixed::Overcommit | Fixed::CpuList | Fixed::Index => b"0\n".to_vec(),
        Fixed::LogRestriction | Fixed::CpuMask => b"1\n".to_vec(),
        Fixed::NodeName => system::name_setting(&disk.host_names(thread).node),
        Fixed::DomainName => system::name_setting(&disk.host_names(thread).domain),
        Fixed::SystemName => system::setting(calls::SYSTEM_NAME),
        Fixed::Release => system::setting(calls::RELEASE),
        Fixed::Build => system::setting(calls::BUILD),
        // (CPU が 32 個までのカーネルの、番号の上限の初めの値)
        Fixed::MostProcesses => b"32768\n".to_vec(),
        Fixed::LastCapability => format!("{}\n", capability::LAST).into_bytes(),
        Fixed::ControlGroups => b"0::/\n".to_vec(),
        Fixed::GroupLimit => format!("{}\n", limits::SUPPLEMENTARY_GROUPS_MAX).into_bytes(),
        Fixed::MostEvents => format!("{}\n", inotify::MOST_EVENTS).into_bytes(),
        Fixed::MostInstances => format!("{}\n", inotify::MOST_INSTANCES).into_bytes(),
        Fixed::Nothing => b"\n".to_vec(),
        Fixed::LocalDistance => b"10\n".to_vec(),
        Fixed::ByteOrder => b"little\n".to_vec(),
        Fixed::Limit(limit) => ipclimits::setting(limit),
        Fixed::MostWatches => format!("{}\n", inotify::MOST_WATCHES).into_bytes(),
        Fixed::Routes => net::ROUTES.to_vec(),
        // (-1 は、番号が決まっていないこと。Linux は改行を付けない)
        Fixed::LoginUid => u32::MAX.to_string().into_bytes(),
        Fixed::TtyDrivers => TTY_DRIVERS.to_vec(),
        Fixed::Devices => net::devices(netlink::interfaces(disk.files.network_source()).iter().map(|interface| interface.name)),
    }
}

/// 識別子 `which` の一行。乱数はホストから受け取る。
pub(super) fn identified<I: Input, S: Store>(which: Identifier, disk: &mut Disk<S>, input: &mut I) -> Result<Vec<u8>, End> {
    let mut drawn = || {
        let mut bytes = [0; 16];
        input.random(&mut bytes).map(|()| bytes).map_err(End::Host)
    };
    Ok(identifier(match which {
        Identifier::Fresh => drawn()?,
        Identifier::Boot => match disk.boot_id {
            Some(bytes) => bytes,
            None => *disk.boot_id.insert(drawn()?),
        },
    }))
}

/// プロセス `reader` が読む、インターネットのソケットの行。利用者はその名前空間の番号。
fn rows<S: Store>(disk: &Disk<S>, reader: u32, transport: Transport) -> Vec<InternetRow> {
    let users = disk.users.view(reader).users;
    let mut rows = disk.files.internet_rows(transport);
    for row in &mut rows {
        row.user = users.seen(Global::new(row.user));
    }
    rows
}
