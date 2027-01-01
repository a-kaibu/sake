//! プログラムの実行のためのファイル: 実行できるものを引く、動いているプログラム、プロセスを見せる `/proc`。

mod run;
mod namespaces;

#[cfg(flux)]
use crate::Failure;
use crate::{Answer, Files, Identity, Manner};
use crate::name::Name;
use crate::open::stored;
use crate::processes::Process;
use crate::shown::{Device, Kind, Shown};
use crate::store::Store;
use crate::tree::{Fixed, IdFile, Magic, NewBody, NodeId, OPEN_DIRECTORY, Origin, RIGHTS, MountList, Told};

/// `/proc/<番号>` の `cmdline` と `stat` の権限 (誰でも読める)。
const TOLD_RIGHTS: u16 = 0o444;
/// 持ち主の書ける設定のファイルの権限。
const SETTING_RIGHTS: u16 = 0o644;
/// 持ち主だけが読むファイルの権限。
const SECRET_RIGHTS: u16 = 0o400;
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

/// 実行するファイルと、それを引いた名前。名前を付け替えれば追い、外せば最後の名前を覚えている。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub(crate) node: NodeId,
    /// 名前のあるディレクトリ。
    pub(crate) parent: NodeId,
    pub(crate) name: Name,
    /// 名前が外れたか。
    pub(crate) gone: bool,
}

impl Program {
    /// `parent` の中の `name` で引いたものか。
    pub(crate) fn is(&self, parent: NodeId, name: &Name) -> bool {
        !self.gone && self.parent == parent && self.name == *name
    }

    /// 動いている間、木の中の使っているもの。
    pub(crate) const fn uses(&self) -> [NodeId; 2] {
        [self.node, self.parent]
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
        let content = program.node.get();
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
        let planted = self.tree.plant(&self.rules, path, NewBody::File, owner, owner, mode)?;
        let content = planted.node.get();
        self.store.create(content).map_err(stored)?;
        self.store.write(content, 0, contents).map_err(stored)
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
        self.expose(b"/proc", NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        self.reveal(self.tree.process(), system)?;
        self.expose(b"/proc/self", NewBody::Magic(Magic::Current), (system, RIGHTS), system)?;
        for (name, told) in [(&b"/proc/meminfo"[..], Told::Memory), (b"/proc/uptime", Told::Uptime), (b"/proc/cpuinfo", Told::Processors), (b"/proc/loadavg", Told::Load), (b"/proc/stat", Told::Statistics), (b"/proc/modules", Told::Fixed(Fixed::Modules)), (b"/proc/version", Told::Fixed(Fixed::Version)), (b"/proc/filesystems", Told::Fixed(Fixed::Filesystems)), (b"/proc/partitions", Told::Fixed(Fixed::Partitions))] {
            self.expose(name, NewBody::Told(told), (system, TOLD_RIGHTS), system)?;
        }
        self.show_settings(system)?;
        self.expose(b"/proc/net", NewBody::Link(b"self/net".as_slice().into()), (system, RIGHTS), system)?;
        self.expose(b"/proc/mounts", NewBody::Link(b"self/mounts".as_slice().into()), (system, RIGHTS), system)
    }

    /// 値を持つ設定を `/proc/sys` に置く。並びは付けたのが新しい順なので、Linux の名前の順と逆に置く。
    fn show_settings(&mut self, system: Identity) -> Answer<()> {
        for directory in [&b"/proc/sys"[..], b"/proc/sys/vm", b"/proc/sys/kernel", b"/proc/sys/fs", b"/proc/sys/fs/inotify"] {
            self.expose(directory, NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        }
        for (name, fixed, rights) in [
            (&b"/proc/sys/fs/inotify/max_user_watches"[..], Fixed::MostWatches, SETTING_RIGHTS),
            (b"/proc/sys/fs/inotify/max_user_instances", Fixed::MostInstances, SETTING_RIGHTS),
            (b"/proc/sys/fs/inotify/max_queued_events", Fixed::MostEvents, SETTING_RIGHTS),
            (b"/proc/sys/vm/overcommit_memory", Fixed::Overcommit, SETTING_RIGHTS),
            (b"/proc/sys/kernel/version", Fixed::Build, TOLD_RIGHTS),
            (b"/proc/sys/kernel/tainted", Fixed::Tainted, SETTING_RIGHTS),
            (b"/proc/sys/kernel/ostype", Fixed::SystemName, TOLD_RIGHTS),
            (b"/proc/sys/kernel/osrelease", Fixed::Release, TOLD_RIGHTS),
            (b"/proc/sys/kernel/ngroups_max", Fixed::GroupLimit, TOLD_RIGHTS),
            (b"/proc/sys/kernel/hostname", Fixed::NodeName, SETTING_RIGHTS),
            (b"/proc/sys/kernel/domainname", Fixed::DomainName, SETTING_RIGHTS),
            (b"/proc/sys/kernel/dmesg_restrict", Fixed::LogRestriction, SETTING_RIGHTS),
        ] {
            self.expose(name, NewBody::Told(Told::Fixed(fixed)), (system, rights), system)?;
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
        self.expose(b"/dev", NewBody::Directory, (system, DEVICE_DIRECTORY), system)?;
        for (name, device) in [(&b"null"[..], Device::Null), (b"zero", Device::Zero), (b"full", Device::Full), (b"random", Device::Random), (b"urandom", Device::Urandom)] {
            self.tree.plant(&self.rules, &[b"/dev/", name].concat(), NewBody::Device(device), system, system, DEVICE_RIGHTS)?;
        }
        for (name, to) in DESCRIPTOR_NAMES {
            self.expose(name, NewBody::Link(to.into()), (system, RIGHTS), system)?;
        }
        // (疑似端末と `/dev/shm` は Linux だけに置く)
        if self.rules.manner == Manner::Linux {
            self.show_terminals(system)?;
            self.expose(b"/dev/shm", NewBody::Directory, (system, SHARED_RIGHTS), system)?;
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

    /// `/proc` でプロセス `process` を見せる。持ち主は今のプロセスの利用者。[`Files::show_processes`] の後に使う。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/proc/<番号>/exe` は、そのプロセスの動かしているプログラムを指す @test(running_programs_match_linux) @test(processes_share_what_was_open)
    pub fn reveal(&mut self, process: Process, system: Identity) -> Answer<()> {
        let inner = [b"/proc/", process.name().as_slice()].concat();
        self.expose(&inner, NewBody::Directory, (self.own.identity, PROCESS_DIRECTORY), system)?;
        // (並びは付けたのが新しい順なので、Linux の順と逆に置く)
        for (name, told, rights) in [
            (&b"/mountinfo"[..], Told::Mounts(process, MountList::Info), TOLD_RIGHTS),
            (b"/mounts", Told::Mounts(process, MountList::Table), TOLD_RIGHTS),
        ] {
            self.expose(&[&inner, name].concat(), NewBody::Told(told), (self.own.identity, rights), system)?;
        }
        self.expose(&[&inner, b"/exe".as_slice()].concat(), NewBody::Magic(Magic::Program(process)), (self.own.identity, RIGHTS), system)?;
        self.expose(&[&inner, b"/root".as_slice()].concat(), NewBody::Magic(Magic::Root(process)), (self.own.identity, RIGHTS), system)?;
        self.expose(&[&inner, b"/cwd".as_slice()].concat(), NewBody::Magic(Magic::Place(process)), (self.own.identity, RIGHTS), system)?;
        for (name, told, rights) in [
            (&b"/maps"[..], Told::Maps(process), TOLD_RIGHTS),
            (b"/stat", Told::Status(process), TOLD_RIGHTS),
            (b"/cmdline", Told::Arguments(process), TOLD_RIGHTS),
            (b"/comm", Told::Name(process), SETTING_RIGHTS),
            (b"/uid_map", Told::IdMap(process, IdFile::Users), SETTING_RIGHTS),
            (b"/gid_map", Told::IdMap(process, IdFile::Groups), SETTING_RIGHTS),
            (b"/setgroups", Told::IdMap(process, IdFile::Setgroups), SETTING_RIGHTS),
            (b"/status", Told::Report(process), TOLD_RIGHTS),
            (b"/environ", Told::Environment(process), SECRET_RIGHTS),
        ] {
            self.expose(&[&inner, name].concat(), NewBody::Told(told), (self.own.identity, rights), system)?;
        }
        let network = [&inner, b"/net".as_slice()].concat();
        self.expose(&network, NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        for (name, told) in [(&b"/route"[..], Told::Fixed(Fixed::Routes)), (b"/unix", Told::LocalSockets), (b"/udp", Told::Fixed(Fixed::Udp)), (b"/tcp", Told::Fixed(Fixed::Tcp)), (b"/raw", Told::Fixed(Fixed::Raw)), (b"/dev", Told::Fixed(Fixed::Devices))] {
            self.expose(&[&network, name].concat(), NewBody::Told(told), (system, TOLD_RIGHTS), system)?;
        }
        self.expose_namespaces(&[&inner, b"/ns".as_slice()].concat(), system)?;
        let descriptors = [&inner, b"/fd".as_slice()].concat();
        self.expose_descriptors(&descriptors, process, system)
    }

    /// `/proc` の下に、プロセス `process` の `fd` のディレクトリを置く。
    fn expose_descriptors(&mut self, path: &[u8], process: Process, system: Identity) -> Answer<()> {
        let owner = self.own.identity;
        self.tree.plant_descriptors(&self.rules, path, process, system, owner)
    }

    /// `/proc` の下に一つ置く。
    fn expose(&mut self, path: &[u8], body: NewBody, own: (Identity, u16), system: Identity) -> Answer<()> {
        let planted = self.tree.plant(&self.rules, path, body, system, own.0, own.1)?;
        let origin = if path == b"/dev/shm" {
            Origin::Shared
        } else if path.starts_with(b"/proc/sys") {
            Origin::Settings
        } else if path.starts_with(b"/proc") {
            Origin::Processes
        } else {
            Origin::Devices
        };
        self.tree.belong_to_system(planted.node, origin)
    }

}
