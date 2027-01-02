//! プログラムの実行のためのファイル: 実行できるものを引く、動いているプログラム、プロセスを見せる `/proc`。

mod run;
mod namespaces;
mod memory;
mod own;
pub use self::memory::AddressSpace;
mod reveal;
mod system;

use crate::store::ContentId;
#[cfg(flux)]
use crate::Failure;
use crate::{Answer, Files, Identity, Manner};
use crate::name::Name;
use crate::open::stored;
use crate::processes::Process;
use crate::tree::mounts::Spot;
use crate::shown::{Device, Kind, Shown};
use crate::store::Store;
use crate::tree::Listing;
use crate::tree::volumes::Founding;
use crate::tree::{Fixed, Identifier, Ipc, IpcLimit, Magic, NewBody, NodeId, OPEN_DIRECTORY, Origin, RIGHTS, Told};

/// `/proc/<番号>` の `cmdline` と `stat` の権限 (誰でも読める)。
const TOLD_RIGHTS: u16 = 0o444;
/// 持ち主の書ける設定のファイルの権限。
const SETTING_RIGHTS: u16 = 0o644;
/// 持ち主だけが読むファイルの権限。
const SECRET_RIGHTS: u16 = 0o400;
/// `mem` の権限。
const MEMORY_RIGHTS: u16 = 0o600;
/// `/proc` のディレクトリの権限。
const PROCESS_DIRECTORY: u16 = 0o555;
/// `/dev` に置く、記述子を指すリンクと、その指す先。
/// `/dev/shm` は誰でも作れて、消せるのは持ち主だけ。
const SHARED_RIGHTS: u16 = 0o1777;
const DESCRIPTOR_NAMES: [(&[u8], &[u8]); 4] = [(b"/dev/fd", b"/proc/self/fd"), (b"/dev/stdin", b"/proc/self/fd/0"), (b"/dev/stdout", b"/proc/self/fd/1"), (b"/dev/stderr", b"/proc/self/fd/2")];
/// `/dev` の権限。
const DEVICE_DIRECTORY: u16 = 0o755;
/// 装置の権限。
const DEVICE_RIGHTS: u16 = 0o666;
/// `/dev/kmsg` の権限。持ち主だけが書ける。
const LOG_RIGHTS: u16 = 0o644;

/// 実行するファイルと、それを引いた名前。名前を付け替えれば追い、外せば最後の名前を覚えている。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub(crate) node: Spot,
    /// 名前のあるディレクトリ。
    pub(crate) parent: Spot,
    pub(crate) name: Name,
    /// 名前が外れたか。
    pub(crate) gone: bool,
}

impl Program {
    /// `parent` の中の `name` で引いたものか。
    pub(crate) fn is(&self, parent: NodeId, name: &Name) -> bool {
        !self.gone && self.parent.node == parent && self.name == *name
    }

    /// 動いている間、木の中の使っているもの。
    pub(crate) const fn uses(&self) -> [NodeId; 2] {
        [self.node.node, self.parent.node]
    }
}

impl<S: Store> Files<S> {
    /// 根からの名前 `path` に、`owner` の持つディレクトリを置き、そこに居る。途中に無いディレクトリは `above` が持つ。
    ///
    /// # 契約
    /// - 拒む: 途中がディレクトリでないか、もう在れば `Refusal`
    /// - 後: 今のディレクトリは、新しい空のディレクトリ @test(sake-linux disk::tests::a_program_starts_in_an_empty_directory)
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, &[u8], Identity, Identity, u16) -> Result<(), Failure>)]
    pub fn settle(&mut self, path: &[u8], above: Identity, owner: Identity, mode: u16) -> Answer<()> {
        let home = self.tree.plant(&self.rules, path, NewBody::Directory, above, owner, mode)?.node;
        let freed = self.tree.stand(self.tree.process(), Some(home))?;
        self.discard(freed)
    }

    /// 根からの名前 `path` に、`owner` の持つ空のディレクトリを置く。途中に無いディレクトリも `owner` が持つ。
    ///
    /// # 契約
    /// - 拒む: 途中がディレクトリでないか、もう在れば `Refusal`
    /// - 後: `path` は権限 `mode` の空のディレクトリで、居る所は変わらない @test(sake-linux disk::tests::a_shared_temporary_directory_is_there)
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, &[u8], Identity, u16) -> Result<(), Failure>)]
    pub fn furnish(&mut self, path: &[u8], owner: Identity, mode: u16) -> Answer<()> {
        self.tree.plant(&self.rules, path, NewBody::Directory, owner, owner, mode)?;
        Ok(())
    }

    /// 根からの名前 `path` に、内容 `contents` の、`owner` の持つ誰でも実行できるファイルを置き、それを動いているプログラムにする。
    ///
    /// # 契約
    /// - 拒む: 途中がディレクトリでないか、もう在るか、置き場所が足りなければ `Refusal`
    /// - 後: 動いているプログラムは `path` のファイル @test(running_programs_match_linux)
    /// - 失敗: 変えうる self — 名前を作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, &[u8], Identity, &[u8]) -> Result<(), Failure>)]
    pub fn install(&mut self, path: &[u8], owner: Identity, contents: &[u8]) -> Answer<()> {
        let program = self.tree.plant(&self.rules, path, NewBody::File, owner, owner, OPEN_DIRECTORY)?;
        let content = program.node.node.content();
        self.store.create(content).map_err(stored)?;
        self.store.write(content, 0, contents).map_err(stored)?;
        self.run(program)
    }

    /// 始めから在るファイルを、権限を確かめずに置く。途中に無いディレクトリは、誰でもたどれるものを作る。持ち主はファイルもディレクトリも `owner`。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`、内容を置けなければその理由
    /// - 後: `path` は `contents` の内容の、権限 `mode` のファイル @test(sake-linux disk::tests::the_users_are_named)
    /// - 失敗: 変えうる self — 名前を作った後で断る
    pub fn supply(&mut self, path: &[u8], owner: Identity, mode: u16, contents: &[u8]) -> Answer<()> {
        let content = self.supply_empty(path, owner, mode)?;
        self.store.write(content, 0, contents).map_err(stored)
    }

    /// 始めから在る空のファイルを、権限を確かめずに置き、その内容の番号を返す。途中に無いディレクトリは、誰でもたどれるものを作る。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`、内容を作れなければその理由
    /// - 後: `path` は権限 `mode` の空のファイルで、返すのはその内容の番号 @test(sake-linux disk::tests::the_users_are_named)
    /// - 失敗: 変えうる self — 名前を作った後で断る
    pub(crate) fn supply_empty(&mut self, path: &[u8], owner: Identity, mode: u16) -> Answer<ContentId> {
        let planted = self.tree.plant(&self.rules, path, NewBody::File, owner, owner, mode)?;
        let content = planted.node.node.content();
        self.store.create(content).map_err(stored)?;
        Ok(content)
    }

    /// 始めから在る、`to` を指すシンボリックリンクを、権限を確かめずに置く。途中に無いディレクトリは、誰でもたどれるものを作る。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `path` は `to` を指すリンクで、`owner` が持つ @test(sake-linux disk::tests::the_host_puts_folders_programs_and_links)
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る
    pub fn supply_link(&mut self, path: &[u8], owner: Identity, to: &[u8]) -> Answer<()> {
        self.tree.plant(&self.rules, path, NewBody::Link(to.into()), owner, owner, RIGHTS)?;
        Ok(())
    }

    /// プロセスを見せる `/proc` を置き、今のプロセスを見せる。知らない名前は無いと答えずに止める。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/proc/self` は、いつも今のプロセスの `/proc/<番号>` を指す @test(running_programs_match_linux) @test(processes_share_what_was_open)
    /// - 失敗: 変えうる self.tree — 前の名前を置いた後で断る @test(a_failed_program_leaves_the_tables_whole)
    pub fn show_processes(&mut self, system: Identity) -> Answer<()> {
        // (`mounts` の並びは繋いだ順で、Linux は `/sys` が `/proc` より先)
        self.show_system(system)?;
        self.found_volume(b"/proc", (system, PROCESS_DIRECTORY), Origin::Processes)?;
        self.reveal(self.tree.process(), system)?;
        self.expose(b"/proc/self", NewBody::Magic(Magic::Current), (system, RIGHTS), system)?;
        self.expose(b"/proc/thread-self", NewBody::Magic(Magic::CurrentThread), (system, RIGHTS), system)?;
        for (name, told) in [(&b"/proc/meminfo"[..], Told::Memory), (b"/proc/uptime", Told::Uptime), (b"/proc/cpuinfo", Told::Processors), (b"/proc/loadavg", Told::Load), (b"/proc/stat", Told::Statistics), (b"/proc/vmstat", Told::Paging), (b"/proc/locks", Told::Locks), (b"/proc/modules", Told::Fixed(Fixed::Modules)), (b"/proc/version", Told::Fixed(Fixed::Version)), (b"/proc/filesystems", Told::Fixed(Fixed::Filesystems)), (b"/proc/partitions", Told::Fixed(Fixed::Partitions)), (b"/proc/swaps", Told::Fixed(Fixed::Swaps))] {
            self.expose(name, NewBody::Told(told), (system, TOLD_RIGHTS), system)?;
        }
        self.show_settings(system)?;
        for directory in [&b"/proc/bus"[..], b"/proc/fs"] {
            self.expose(directory, NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        }
        self.expose(b"/proc/sysvipc", NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        self.expose(b"/proc/tty", NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        self.expose(b"/proc/tty/drivers", NewBody::Told(Told::Fixed(Fixed::TtyDrivers)), (system, TOLD_RIGHTS), system)?;
        for (name, list) in [(&b"/proc/sysvipc/msg"[..], Ipc::Messages), (b"/proc/sysvipc/sem", Ipc::Semaphores), (b"/proc/sysvipc/shm", Ipc::Segments)] {
            self.expose(name, NewBody::Told(Told::Listed(list)), (system, TOLD_RIGHTS), system)?;
        }
        self.expose(b"/proc/net", NewBody::Link(b"self/net".as_slice().into()), (system, RIGHTS), system)?;
        self.expose(b"/proc/mounts", NewBody::Link(b"self/mounts".as_slice().into()), (system, RIGHTS), system)
    }

    /// 値を持つ設定を `/proc/sys` に置く。並びは付けたのが新しい順なので、Linux の名前の順と逆に置く。
    fn show_settings(&mut self, system: Identity) -> Answer<()> {
        for directory in [&b"/proc/sys"[..], b"/proc/sys/vm", b"/proc/sys/kernel", b"/proc/sys/fs", b"/proc/sys/fs/inotify", b"/proc/sys/kernel/random", b"/proc/sys/net", b"/proc/sys/net/core"] {
            self.expose(directory, NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        }
        for (name, fixed, rights) in [
            (&b"/proc/sys/fs/inotify/max_user_watches"[..], Fixed::MostWatches, SETTING_RIGHTS),
            (b"/proc/sys/fs/inotify/max_user_instances", Fixed::MostInstances, SETTING_RIGHTS),
            (b"/proc/sys/fs/inotify/max_queued_events", Fixed::MostEvents, SETTING_RIGHTS),
            (b"/proc/sys/vm/overcommit_memory", Fixed::Overcommit, SETTING_RIGHTS),
            (b"/proc/sys/vm/swappiness", Fixed::Swappiness, SETTING_RIGHTS),
            (b"/proc/sys/fs/nr_open", Fixed::MostDescriptors, SETTING_RIGHTS),
            (b"/proc/sys/net/core/somaxconn", Fixed::MostWaiting, SETTING_RIGHTS),
            (b"/proc/sys/kernel/version", Fixed::Build, TOLD_RIGHTS),
            (b"/proc/sys/kernel/tainted", Fixed::Tainted, SETTING_RIGHTS),
            (b"/proc/sys/kernel/shmmni", Fixed::Limit(IpcLimit::Segments), SETTING_RIGHTS),
            (b"/proc/sys/kernel/shmmax", Fixed::Limit(IpcLimit::SegmentBytes), SETTING_RIGHTS),
            (b"/proc/sys/kernel/shmall", Fixed::Limit(IpcLimit::SegmentPages), SETTING_RIGHTS),
            (b"/proc/sys/kernel/sem", Fixed::Limit(IpcLimit::Semaphores), SETTING_RIGHTS),
            (b"/proc/sys/kernel/pid_max", Fixed::MostProcesses, TOLD_RIGHTS),
            (b"/proc/sys/kernel/ostype", Fixed::SystemName, TOLD_RIGHTS),
            (b"/proc/sys/kernel/osrelease", Fixed::Release, TOLD_RIGHTS),
            (b"/proc/sys/kernel/ngroups_max", Fixed::GroupLimit, TOLD_RIGHTS),
            (b"/proc/sys/kernel/msgmni", Fixed::Limit(IpcLimit::MessageQueues), SETTING_RIGHTS),
            (b"/proc/sys/kernel/msgmnb", Fixed::Limit(IpcLimit::QueueBytes), SETTING_RIGHTS),
            (b"/proc/sys/kernel/msgmax", Fixed::Limit(IpcLimit::MessageBytes), SETTING_RIGHTS),
            (b"/proc/sys/kernel/hostname", Fixed::NodeName, SETTING_RIGHTS),
            (b"/proc/sys/kernel/domainname", Fixed::DomainName, SETTING_RIGHTS),
            (b"/proc/sys/kernel/dmesg_restrict", Fixed::LogRestriction, SETTING_RIGHTS),
            (b"/proc/sys/kernel/cap_last_cap", Fixed::LastCapability, TOLD_RIGHTS),
        ] {
            self.expose(name, NewBody::Told(Told::Fixed(fixed)), (system, rights), system)?;
        }
        self.show_random(system)
    }

    /// `/proc/sys/kernel/random` の中身を置く。
    fn show_random(&mut self, system: Identity) -> Answer<()> {
        for (name, told, rights) in [
            (&b"write_wakeup_threshold"[..], Told::Fixed(Fixed::WakeupThreshold), SETTING_RIGHTS),
            (b"uuid", Told::Identifier(Identifier::Fresh), TOLD_RIGHTS),
            (b"urandom_min_reseed_secs", Told::Fixed(Fixed::ReseedSeconds), SETTING_RIGHTS),
            (b"poolsize", Told::Fixed(Fixed::PoolSize), TOLD_RIGHTS),
            (b"entropy_avail", Told::Fixed(Fixed::Entropy), TOLD_RIGHTS),
            (b"boot_id", Told::Identifier(Identifier::Boot), TOLD_RIGHTS),
        ] {
            self.expose(&[b"/proc/sys/kernel/random/", name].concat(), NewBody::Told(told), (system, rights), system)?;
        }
        Ok(())
    }

    /// 実行の外に居るプロセス `process` を覚える。`/proc` に見せず、その番号を無いとも答えない。
    ///
    /// # 契約
    /// - 後: `/proc/<番号>` は、無いと答えずに止める @test(processes_behave_like_linux)
    pub fn overlook(&mut self, process: Process) {
        self.tree.overlook(process);
    }

    /// 記憶を持たない装置と、`/proc/self/fd` を指す名前を `/dev` に置く。`/dev` の知らない名前は、無いと答えずに止める。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/dev/null`・`zero`・`full`・`random`・`urandom` は、誰でも読み書きできる装置 @test(devices_match_linux)
    /// - 後: `/dev/fd`・`stdin`・`stdout`・`stderr` は、`/proc/self/fd` の下へのリンク @test(processes_share_what_was_open)
    /// - 失敗: 変えうる self.tree — 前の名前を置いた後で断る @test(a_failed_program_leaves_the_tables_whole)
    pub fn show_devices(&mut self, system: Identity) -> Answer<()> {
        self.found_volume(b"/dev", (system, DEVICE_DIRECTORY), Origin::Devices)?;
        for (name, device) in [(&b"null"[..], Device::Null), (b"zero", Device::Zero), (b"full", Device::Full), (b"random", Device::Random), (b"urandom", Device::Urandom)] {
            self.tree.plant(&self.rules, &[b"/dev/", name].concat(), NewBody::Device(device), system, system, DEVICE_RIGHTS)?;
        }
        for (name, to) in DESCRIPTOR_NAMES {
            self.expose(name, NewBody::Link(to.into()), (system, RIGHTS), system)?;
        }
        // (疑似端末と `/dev/shm` は Linux だけに置く)
        if self.rules.manner == Manner::Linux {
            self.show_terminals(system)?;
            self.found_volume(b"/dev/shm", (system, SHARED_RIGHTS), Origin::Shared)?;
            self.tree.plant(&self.rules, b"/dev/kmsg", NewBody::Device(Device::KernelLog), system, system, LOG_RIGHTS)?;
        }
        Ok(())
    }

    /// 記述子 `fd` の指す装置。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 装置を開いた記述子ならその装置、他は `None` @test(devices_match_linux)
    pub fn device(&self, fd: i32) -> Answer<Option<Device>> {
        match self.stat_open(fd)? {
            Shown::Node(stat) => Ok(match stat.kind {
                Kind::Device(device) => Some(device),
                Kind::File | Kind::Directory | Kind::Link | Kind::Fifo | Kind::Socket => None,
            }),
            Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => Ok(None),
        }
    }

    /// `/proc` の下の `inner` に、プロセス `process` の `fd` と `fdinfo` のディレクトリを置く。`fdinfo` の節を返す。
    pub(super) fn expose_descriptors(&mut self, inner: &[u8], process: Process, (system, owner): (Identity, Identity)) -> Answer<NodeId> {
        self.tree.plant_descriptors(&self.rules, &[inner, b"/fd".as_slice()].concat(), (process, Listing::Links), system, owner)?;
        self.tree.plant_descriptors(&self.rules, &[inner, b"/fdinfo".as_slice()].concat(), (process, Listing::Details), system, owner)
    }

    /// `path` に別の置き場所を繋ぐ。
    pub(super) fn found_volume(&mut self, path: &'static [u8], (owner, mode): (Identity, u16), origin: Origin) -> Answer<()> {
        self.tree.found_volume(&self.rules, path, Founding { owner, mode, origin })
    }

    /// `/proc` の下に一つ置く。
    pub(super) fn expose(&mut self, path: &[u8], body: NewBody, own: (Identity, u16), system: Identity) -> Answer<()> {
        let planted = self.tree.plant(&self.rules, path, body, system, own.0, own.1)?;
        let origin = if path.starts_with(b"/sys") {
            Origin::System
        } else if path.starts_with(b"/proc/sys") {
            Origin::Settings
        } else if path.starts_with(b"/proc") {
            Origin::Processes
        } else {
            Origin::Devices
        };
        self.tree.belong_to_system(planted.node.node, origin)
    }

}
