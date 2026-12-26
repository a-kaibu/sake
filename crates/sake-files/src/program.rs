//! プログラムの実行のためのファイル: 実行できるものを引く、動いているプログラム、プロセスを見せる `/proc`。

use crate::name::Name;
use crate::open::{LastLink, stored};
use crate::path::Path;
use crate::processes::Process;
use crate::store::Store;
use crate::shown::{Device, Kind, Shown};
use crate::tree::{Fixed, Told};
use crate::table::Target;
use crate::tree::{Body, End, Last, Magic, NewBody, NodeId, OPEN_DIRECTORY, Origin, RIGHTS, SEARCH};
use crate::{Answer, Failure, Files, Identity, Refusal};

/// `/proc/<番号>` の `cmdline` と `stat` の権限 (誰でも読める)。
const TOLD_RIGHTS: u16 = 0o444;
/// 持ち主の書ける設定のファイルの権限。
const SETTING_RIGHTS: u16 = 0o644;
/// 持ち主だけが読むファイルの権限。
const SECRET_RIGHTS: u16 = 0o400;
/// `/proc` のディレクトリの権限。
const PROCESS_DIRECTORY: u16 = 0o555;
/// `/dev` に置く、記述子を指すリンクと、その指す先。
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 権限はどの値でも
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 権限はどの値でも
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 名前を作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 名前を作った後で断る
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る
    ///
    /// 篩型で絞らない: 名前はどのバイト列でも
    pub fn supply_link(&mut self, path: &[u8], owner: Identity, to: &[u8]) -> Answer<()> {
        self.tree.plant(&self.rules, path, NewBody::Link(to.into()), owner, owner, RIGHTS)?;
        Ok(())
    }

    /// プロセスを見せる `/proc` を置き、今のプロセスを見せる。知らない名前は無いと答えずに止める。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/proc/self` は、いつも今のプロセスの `/proc/<番号>` を指す @test(running_programs_match_linux) @test(processes_share_what_was_open)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 前の名前を置いた後で断る @test(a_failed_program_leaves_the_tables_whole)
    pub fn show_processes(&mut self, system: Identity) -> Answer<()> {
        self.expose(b"/proc", NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        self.reveal(self.tree.process(), system)?;
        self.expose(b"/proc/self", NewBody::Magic(Magic::Current), (system, RIGHTS), system)?;
        for (name, told) in [(&b"/proc/meminfo"[..], Told::Memory), (b"/proc/uptime", Told::Uptime), (b"/proc/cpuinfo", Told::Processors), (b"/proc/loadavg", Told::Load), (b"/proc/stat", Told::Statistics), (b"/proc/modules", Told::Fixed(Fixed::Modules)), (b"/proc/version", Told::Fixed(Fixed::Version)), (b"/proc/filesystems", Told::Fixed(Fixed::Filesystems)), (b"/proc/partitions", Told::Fixed(Fixed::Partitions))] {
            self.expose(name, NewBody::Told(told), (system, TOLD_RIGHTS), system)?;
        }
        for directory in [&b"/proc/sys"[..], b"/proc/sys/kernel"] {
            self.expose(directory, NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        }
        for (name, fixed) in [(&b"/proc/sys/kernel/tainted"[..], Fixed::Tainted), (b"/proc/sys/kernel/dmesg_restrict", Fixed::LogRestriction), (b"/proc/sys/kernel/hostname", Fixed::NodeName), (b"/proc/sys/kernel/domainname", Fixed::DomainName)] {
            self.expose(name, NewBody::Told(Told::Fixed(fixed)), (system, SETTING_RIGHTS), system)?;
        }
        for (name, fixed) in [(&b"/proc/sys/kernel/ostype"[..], Fixed::SystemName), (b"/proc/sys/kernel/osrelease", Fixed::Release), (b"/proc/sys/kernel/version", Fixed::Build)] {
            self.expose(name, NewBody::Told(Told::Fixed(fixed)), (system, TOLD_RIGHTS), system)?;
        }
        self.expose(b"/proc/net", NewBody::Link(b"self/net".as_slice().into()), (system, RIGHTS), system)?;
        self.expose(b"/proc/mounts", NewBody::Link(b"self/mounts".as_slice().into()), (system, RIGHTS), system)
    }

    /// 実行の外に居るプロセス `process` を覚える。`/proc` に見せず、その番号を無いとも答えない。
    ///
    /// # 契約
    /// - 後: `/proc/<番号>` は、無いと答えずに止める @test(processes_behave_like_linux)
    /// - 変える: self.tree
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn overlook(&mut self, process: Process) {
        self.tree.overlook(process);
    }

    /// 記憶を持たない装置と、`/proc/self/fd` を指す名前を `/dev` に置く。`/dev` の知らない名前は、無いと答えずに止める。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/dev/null`・`zero`・`full`・`random`・`urandom` は、誰でも読み書きできる装置 @test(devices_match_linux)
    /// - 後: `/dev/fd`・`stdin`・`stdout`・`stderr` は、`/proc/self/fd` の下へのリンク @test(processes_share_what_was_open)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 前の名前を置いた後で断る @test(a_failed_program_leaves_the_tables_whole)
    pub fn show_devices(&mut self, system: Identity) -> Answer<()> {
        self.expose(b"/dev", NewBody::Directory, (system, DEVICE_DIRECTORY), system)?;
        for (name, device) in [(&b"null"[..], Device::Null), (b"zero", Device::Zero), (b"full", Device::Full), (b"random", Device::Random), (b"urandom", Device::Urandom)] {
            self.tree.plant(&self.rules, &[b"/dev/", name].concat(), NewBody::Device(device), system, system, DEVICE_RIGHTS)?;
        }
        for (name, to) in DESCRIPTOR_NAMES {
            self.expose(name, NewBody::Link(to.into()), (system, RIGHTS), system)?;
        }
        Ok(())
    }

    /// 記述子 `fd` の指す装置。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 装置を開いた記述子ならその装置、他は `None` @test(devices_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    pub fn device(&self, fd: i32) -> Answer<Option<Device>> {
        match self.stat_open(fd)? {
            Shown::Node(stat) => Ok(match stat.kind {
                Kind::Device(device) => Some(device),
                Kind::File | Kind::Directory | Kind::Link | Kind::Fifo | Kind::Socket => None,
            }),
            Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } => Ok(None),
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
        let descriptors = [&inner, b"/fd".as_slice()].concat();
        self.expose_descriptors(&descriptors, process, system)?;
        self.expose(&[&inner, b"/exe".as_slice()].concat(), NewBody::Magic(Magic::Program(process)), (self.own.identity, RIGHTS), system)?;
        self.expose(&[&inner, b"/cwd".as_slice()].concat(), NewBody::Magic(Magic::Place(process)), (self.own.identity, RIGHTS), system)?;
        self.expose(&[&inner, b"/root".as_slice()].concat(), NewBody::Magic(Magic::Root), (self.own.identity, RIGHTS), system)?;
        self.expose(&[&inner, b"/mounts".as_slice()].concat(), NewBody::Told(Told::Mounts(process)), (self.own.identity, TOLD_RIGHTS), system)?;
        self.expose(&[&inner, b"/cmdline".as_slice()].concat(), NewBody::Told(Told::Arguments(process)), (self.own.identity, TOLD_RIGHTS), system)?;
        self.expose(&[&inner, b"/comm".as_slice()].concat(), NewBody::Told(Told::Name(process)), (self.own.identity, SETTING_RIGHTS), system)?;
        self.expose(&[&inner, b"/environ".as_slice()].concat(), NewBody::Told(Told::Environment(process)), (self.own.identity, SECRET_RIGHTS), system)?;
        self.expose(&[&inner, b"/stat".as_slice()].concat(), NewBody::Told(Told::Status(process)), (self.own.identity, TOLD_RIGHTS), system)?;
        self.expose(&[&inner, b"/status".as_slice()].concat(), NewBody::Told(Told::Report(process)), (self.own.identity, TOLD_RIGHTS), system)?;
        let network = [&inner, b"/net".as_slice()].concat();
        self.expose(&network, NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        for (name, told) in [(&b"/tcp"[..], Told::Fixed(Fixed::Tcp)), (b"/udp", Told::Fixed(Fixed::Udp)), (b"/raw", Told::Fixed(Fixed::Raw)), (b"/unix", Told::LocalSockets), (b"/route", Told::Fixed(Fixed::Routes))] {
            self.expose(&[&network, name].concat(), NewBody::Told(told), (system, TOLD_RIGHTS), system)?;
        }
        Ok(())
    }

    /// 記述子 `fd` が、内容を OS の層が作るもの (`/proc/<番号>/cmdline`・`/proc/meminfo` など) を読める向きで指すなら、その中身と今の位置。
    ///
    /// # 契約
    /// - 後: そうでない記述子 (開いていないものも) は `None` @test(processes_behave_like_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ `None`)
    #[must_use]
    pub fn told_read(&self, fd: i32) -> Option<(Told, u64)> {
        let description = self.table.description(fd).ok()?;
        let Target::Node(id) = description.target else { return None };
        let Body::Told(told) = self.tree.node(id).ok()?.body else { return None };
        let offset = u64::try_from(description.offset).ok()?;
        description.opened.access.reads().then_some((told, offset))
    }

    /// 記述子 `fd` が、内容を OS の層が作るものを指すなら、その中身。開いた向きは問わない。
    ///
    /// # 契約
    /// - 後: そうでない記述子 (開いていないものも) は `None` @test(processes_behave_like_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ `None`)
    #[must_use]
    pub fn told(&self, fd: i32) -> Option<Told> {
        let Target::Node(id) = self.table.description(fd).ok()?.target else { return None };
        let Body::Told(told) = self.tree.node(id).ok()?.body else { return None };
        Some(told)
    }

    /// [`Files::told_read`] の記述子の位置を、読んだ `count` バイトだけ進める。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 位置は `count` だけ先 @test(processes_behave_like_linux)
    /// - 変える: self.table
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (開いていなければ断る)
    pub fn told_passed(&mut self, fd: i32, count: u64) -> Answer<()> {
        let description = self.table.description_mut(fd)?;
        description.offset = i64::try_from(count).ok().and_then(|count| description.offset.checked_add(count)).ok_or(Refusal::Invalid)?;
        Ok(())
    }

    /// 開いたものに、続きを読むための内容の写しを持たせる。開いたものが無くなれば写しも無くなる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: [`Files::kept`] は `text` @test(processes_behave_like_linux)
    /// - 変える: self.table
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (開いていなければ断る)
    pub fn keep(&mut self, fd: i32, text: Vec<u8>) -> Answer<()> {
        self.table.keep(fd, text)
    }

    /// 開いたものの持つ内容の写し。
    ///
    /// # 契約
    /// - 後: まだ持たせていなければ (開いていない記述子も) `None` @test(processes_behave_like_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ `None`)
    #[must_use]
    pub fn kept(&self, fd: i32) -> Option<&[u8]> {
        self.table.kept(fd)
    }

    /// `/proc` の下に、プロセス `process` の `fd` のディレクトリを置く。
    fn expose_descriptors(&mut self, path: &[u8], process: Process, system: Identity) -> Answer<()> {
        let owner = self.own.identity;
        self.tree.plant_descriptors(&self.rules, path, process, system, owner)
    }

    /// `/proc` の下に一つ置く。
    fn expose(&mut self, path: &[u8], body: NewBody, own: (Identity, u16), system: Identity) -> Answer<()> {
        let planted = self.tree.plant(&self.rules, path, body, system, own.0, own.1)?;
        let origin = if path.starts_with(b"/proc/sys") {
            Origin::Settings
        } else if path.starts_with(b"/proc") {
            Origin::Processes
        } else {
            Origin::Devices
        };
        self.tree.belong_to_system(planted.node, origin)
    }

    /// 名前の指す、実行できるファイル。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければその理由、普通のファイルでないか実行する権限が無ければ `Refusal::Denied`、`link` が断るリンクなら `Refusal::TooManyLinks`、書けるように開いたものがあれば `Refusal::Running`
    /// - 後: ファイルと、それを引いた名前 @test(running_programs_match_linux)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ @test(a_failed_program_leaves_the_tables_whole)
    pub fn executable(&mut self, path: Path<'_>, link: LastLink) -> Answer<Program> {
        let found = self.find(path, match link {
            LastLink::Follow => End::Follow,
            LastLink::Refuse | LastLink::Open => End::Keep,
        })?;
        let node = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        match self.tree.node(node)?.body {
            Body::File => {}
            Body::Directory(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => return Err(Refusal::Denied.into()),
            Body::Link(_) | Body::Magic(_) => return Err(Refusal::TooManyLinks.into()),
        }
        self.tree.permit(node, self.own.identity, SEARCH)?;
        if self.table.writes(node) {
            return Err(Refusal::Running.into());
        }
        match found.last {
            Last::Named(name) => Ok(Program { node, parent: found.parent, name, gone: false }),
            Last::Program(program) | Last::Opened(program) => Ok(program),
            Last::Here | Last::Up | Last::Root | Last::Long(_) => Err(Failure::Broken("名前の無い所にファイルがある")),
        }
    }

    /// 今のプロセスの動かしているプログラム。
    ///
    /// # 契約
    /// - 拒む: まだ始めていなければ `None`
    /// - 後: 最後に [`Files::run`] したもの @test(a_failed_program_leaves_the_tables_whole)
    #[must_use]
    pub fn program(&self) -> Option<Program> {
        self.tree.program(self.tree.process()).ok().cloned()
    }

    /// 実行するファイルの内容の全て。
    ///
    /// # 契約
    /// - 拒む: 置き場所の失敗なら `Refusal`、大きすぎれば `Refusal::Overflow`
    /// - 後: 始めから終わりまでの内容。読んだ時刻を残す @test(running_programs_match_linux)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store — 読む途中で失敗する @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&mut Self, &Program) -> Result<Vec<u8>, Failure>)]
    pub fn code(&mut self, program: &Program) -> Answer<Vec<u8>> {
        let content = program.node.get();
        let size = self.store.size(content).map_err(stored)?;
        let mut code = vec![0; usize::try_from(size).map_err(|_| Refusal::Overflow)?];
        let read = self.store.read(content, 0, &mut code).map_err(stored)?;
        code.truncate(read);
        self.tree.accessed(program.node, self.rules.reading)?;
        Ok(code)
    }

    /// 今のプロセスのプログラムを `program` に替え、替えるときに閉じる印のある記述子を閉じる。
    ///
    /// # 契約
    /// - 前: `program` は、このファイルの木から引いてから変わっていない @caller
    /// - 拒む: 前のプログラムか閉じたファイルの内容を捨てられなければ `Refusal::Io`
    /// - 後: 動いているプログラムは `program` で、印のある記述子は開いていない @test(running_programs_match_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 内容を捨てる前まで変えた後で断る @test(a_failed_program_leaves_the_tables_whole)
    pub fn run(&mut self, program: Program) -> Answer<()> {
        let freed = self.tree.run(self.tree.process(), Some(program))?;
        self.discard(freed)?;
        for fd in self.table.closing() {
            self.close(fd)?;
        }
        Ok(())
    }

    /// 書いてよいように、動いているプログラムでないことを確かめる。
    ///
    /// # 契約
    /// - 拒む: 動いているプログラムのファイルなら `Refusal::Running`
    /// - 後: 他のもの @test(running_programs_match_linux)
    pub(crate) fn idle(&self, id: NodeId) -> Answer<()> {
        if self.tree.runs(id) { Err(Refusal::Running.into()) } else { Ok(()) }
    }
}
