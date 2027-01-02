//! プロセスとそのスレッドを `/proc` に見せ、除く。

use crate::{Answer, Failure, Files, Identity, Refusal, Rules};
use crate::name::{Name, Part, parts, Step};
use crate::namespace::LINKS;
use crate::processes::Process;
use crate::store::Store;
use crate::tree::{Fixed, IdFile, Magic, MountList, NewBody, NodeId, Origin, RIGHTS, Told, Tree};

use super::{MEMORY_RIGHTS, PROCESS_DIRECTORY, SECRET_RIGHTS, SETTING_RIGHTS, TOLD_RIGHTS};

/// `/proc/<番号>` の中の、ディレクトリでない名前。
const FILES: [&[u8]; 19] = [b"auxv", b"cgroup", b"loginuid", b"statm", b"exe", b"cwd", b"root", b"cmdline", b"stat", b"mounts", b"mountinfo", b"comm", b"environ", b"status", b"mem", b"maps", b"smaps", b"uid_map", b"gid_map"];
/// `net` の中の名前。
const NETWORK_FILES: [&[u8]; 6] = [b"tcp", b"udp", b"raw", b"unix", b"route", b"dev"];

/// `/proc/<番号>` の持ち主。
#[derive(Clone, Copy)]
struct Holder {
    /// プロセスの利用者。
    owner: Identity,
    /// `/proc` そのものの持ち主。
    system: Identity,
    /// 呼んだプロセスと違う利用者のもので、リンク先とメモリの様子を読ませないか。
    guarded: bool,
}

impl Holder {
    /// 呼んだ利用者 `owner` 自身のプロセス。
    const fn own(owner: Identity, system: Identity) -> Holder {
        Holder { owner, system, guarded: false }
    }
}

/// `/proc/<番号>/task/<番号>` の名前。
fn task_path(process: Process, thread: u32) -> Vec<u8> {
    [b"/proc/", process.name().as_slice(), b"/task/", &Process(thread).name()].concat()
}

impl<S: Store> Files<S> {
    /// `/proc` でプロセス `process` を見せる。持ち主は今のプロセスの利用者。[`Files::show_processes`] の後に使う。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/proc/<番号>/exe` は、そのプロセスの動かしているプログラムを指し、`task` には長のスレッドがある @test(running_programs_match_linux) @test(processes_share_what_was_open) @test(thread_directories_match_linux)
    pub fn reveal(&mut self, process: Process, system: Identity) -> Answer<()> {
        self.reveal_for(process, Holder::own(self.own.identity, system))
    }

    /// `/proc` で番号 1 の init を見せる。持ち主は `system` で、他の利用者はその中のリンク先もメモリの様子も読めない。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: 他の利用者には `exe`・`cwd`・`root`・`ns` のリンクと `maps` が EACCES @test(process_one_matches_linux)
    pub fn reveal_init(&mut self, system: Identity) -> Answer<()> {
        self.reveal_for(Process(1), Holder { owner: system, system, guarded: true })
    }

    /// プロセス `process` を、`holder` の通りに見せる。
    fn reveal_for(&mut self, process: Process, holder: Holder) -> Answer<()> {
        let inner = [b"/proc/", process.name().as_slice()].concat();
        self.expose(&inner, NewBody::Directory, (holder.owner, PROCESS_DIRECTORY), holder.system)?;
        self.populate(&inner, process, process.0, holder)?;
        let tasks = [&inner, b"/task".as_slice()].concat();
        let directory = self.tree.plant(&self.rules, &tasks, NewBody::Directory, holder.system, holder.owner, PROCESS_DIRECTORY)?;
        self.tree.belong_to_system(directory.node, Origin::Threads)?;
        self.reveal_task(process, process.0, holder)
    }

    /// プロセス `process` の長でないスレッド `thread` を `/proc` に見せる。今のプロセスが `process` のときに呼ぶ。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/proc/<プロセス>/task/<スレッド>` と `/proc/<スレッド>` があり、後のものは `/proc` に並ばない @test(thread_directories_match_linux)
    pub fn add_thread(&mut self, process: Process, thread: u32, system: Identity) -> Answer<()> {
        let holder = Holder::own(self.own.identity, system);
        self.reveal_task(process, thread, holder)?;
        // (`/proc/<スレッド>` は並ばないが、引ける。`task` はプロセスのものを借りる)
        let outer = [b"/proc/", Process(thread).name().as_slice()].concat();
        self.expose(&outer, NewBody::Directory, (self.own.identity, PROCESS_DIRECTORY), system)?;
        self.populate(&outer, process, thread, holder)?;
        let borrowed = [outer.as_slice(), b"/task"].concat();
        let alias = self.tree.plant(&self.rules, &borrowed, NewBody::Directory, system, self.own.identity, PROCESS_DIRECTORY)?;
        self.tree.belong_to_system(alias.node, Origin::Threads)?;
        let tasks = [b"/proc/", process.name().as_slice(), b"/task"].concat();
        let real = self.tree.planted(&self.rules, &tasks)?.ok_or(Failure::Broken("task のディレクトリが無い"))?;
        self.tree.borrow_entries(alias.node, real);
        // (名前空間のリンクは、プロセスの今の指す先にする)
        for (link, _) in LINKS {
            let from = [b"/proc/", process.name().as_slice(), b"/ns/", link].concat();
            for to in [outer.clone(), task_path(process, thread)] {
                self.tree.copy_body(&self.rules, &from, &[to.as_slice(), b"/ns/", link].concat())?;
            }
        }
        self.tree.keep_thread(thread, process);
        Ok(())
    }

    /// `/proc/<プロセス>/task/<スレッド>` を置く。
    fn reveal_task(&mut self, process: Process, thread: u32, holder: Holder) -> Answer<()> {
        let path = task_path(process, thread);
        let directory = self.tree.plant(&self.rules, &path, NewBody::Directory, holder.system, holder.owner, PROCESS_DIRECTORY)?;
        self.tree.belong_to_system(directory.node, Origin::Thread)?;
        self.populate(&path, process, thread, holder)
    }

    /// 終わった長でないスレッド `thread` を `/proc` から除く。見せていなければ何もしない。
    ///
    /// # 契約
    /// - 後: `/proc/<番号>/task/<スレッド>` は無い @test(thread_directories_match_linux)
    pub fn end_thread(&mut self, thread: u32) -> Answer<()> {
        self.table.noted.unblock(thread);
        let Some(process) = self.tree.forget_thread(thread) else { return Ok(()) };
        self.tree.discard_thread(&self.rules, process, thread)
    }

    /// プロセス `process` の長でないスレッドを、全て `/proc` から除く (execve と、プロセスの終わり)。
    ///
    /// # 契約
    /// - 後: `task` に残るのは長のスレッドだけ @test(thread_directories_match_linux)
    pub fn end_threads(&mut self, process: Process) -> Answer<()> {
        for thread in self.tree.threads_of(process) {
            self.end_thread(thread)?;
        }
        Ok(())
    }

    /// この後の `/proc/thread-self` を、スレッド `thread` のものにする。
    pub const fn enter_thread(&mut self, thread: u32) {
        self.tree.enter_thread(thread);
    }

    /// `inner` に、プロセス `process` の中身を置く。内容は番号 `thread` のスレッドのもの。
    fn populate(&mut self, inner: &[u8], process: Process, thread: u32, holder: Holder) -> Answer<()> {
        let Holder { owner: own, system, guarded } = holder;
        let told_of = Process(thread);
        // (並びは付けたのが新しい順なので、Linux の順と逆に置く)
        for (name, told) in [(&b"/mountinfo"[..], Told::Mounts(told_of, MountList::Info)), (b"/mounts", Told::Mounts(told_of, MountList::Table))] {
            self.expose(&[inner, name].concat(), NewBody::Told(told), (own, TOLD_RIGHTS), system)?;
        }
        for (name, magic) in [(&b"/exe"[..], Magic::Program(process)), (b"/root", Magic::Root(process)), (b"/cwd", Magic::Place(process))] {
            let magic = if guarded { Magic::Guarded } else { magic };
            self.expose(&[inner, name].concat(), NewBody::Magic(magic), (own, RIGHTS), system)?;
        }
        for (name, told, rights) in [
            (&b"/mem"[..], Told::AddressSpace(told_of), MEMORY_RIGHTS),
            (b"/maps", Told::Maps(told_of), TOLD_RIGHTS),
            (b"/smaps", Told::Smaps(told_of), TOLD_RIGHTS),
            (b"/statm", Told::Sizes(told_of), TOLD_RIGHTS),
            (b"/cgroup", Told::Fixed(Fixed::ControlGroups), TOLD_RIGHTS),
            (b"/loginuid", Told::Fixed(Fixed::LoginUid), SETTING_RIGHTS),
            (b"/stat", Told::Status(told_of), TOLD_RIGHTS),
            (b"/cmdline", Told::Arguments(told_of), TOLD_RIGHTS),
            (b"/comm", Told::Name(told_of), SETTING_RIGHTS),
            (b"/uid_map", Told::IdMap(told_of, IdFile::Users), SETTING_RIGHTS),
            (b"/gid_map", Told::IdMap(told_of, IdFile::Groups), SETTING_RIGHTS),
            (b"/setgroups", Told::IdMap(told_of, IdFile::Setgroups), SETTING_RIGHTS),
            (b"/timens_offsets", Told::TimeOffsets(told_of), SETTING_RIGHTS),
            (b"/status", Told::Report(told_of), TOLD_RIGHTS),
            (b"/environ", Told::Environment(told_of), SECRET_RIGHTS),
            (b"/auxv", Told::AuxiliaryVector(told_of), SECRET_RIGHTS),
        ] {
            self.expose(&[inner, name].concat(), NewBody::Told(told), (own, rights), system)?;
        }
        if guarded {
            let maps = self.tree.planted(&self.rules, &[inner, b"/maps"].concat())?.ok_or(Failure::Broken("maps が無い"))?;
            self.tree.guard(maps);
        }
        let network = [inner, b"/net".as_slice()].concat();
        self.expose(&network, NewBody::Directory, (system, PROCESS_DIRECTORY), system)?;
        for (name, told) in [(&b"/route"[..], Told::Fixed(Fixed::Routes)), (b"/unix", Told::LocalSockets), (b"/udp", Told::Fixed(Fixed::Udp)), (b"/tcp", Told::Fixed(Fixed::Tcp)), (b"/raw", Told::Fixed(Fixed::Raw)), (b"/dev", Told::Fixed(Fixed::Devices))] {
            self.expose(&[&network, name].concat(), NewBody::Told(told), (system, TOLD_RIGHTS), system)?;
        }
        self.expose_namespaces(&[inner, b"/ns".as_slice()].concat(), (system, own))?;
        if guarded {
            for (link, _) in LINKS {
                let path = [inner, b"/ns/", link].concat();
                self.tree.set_magic(&self.rules, &path, Magic::Guarded)?;
            }
        }
        let details = self.expose_descriptors(inner, process, (system, own))?;
        if guarded {
            self.tree.guard(details);
        }
        Ok(())
    }
}

impl Tree {
    /// `/proc` からプロセス `process` を除く。
    pub(crate) fn hide(&mut self, rules: &Rules, process: Process) -> Answer<()> {
        let absent = Failure::Broken("/proc に見せていないプロセス");
        let all = self.planted(rules, b"/proc")?.ok_or(absent)?;
        let own = self.directory(all)?.entry(&named(rules, &process.name())?).ok_or(absent)?;
        for thread in self.threads_of(process) {
            self.forget_thread(thread);
            self.discard_thread(rules, process, thread)?;
        }
        self.discard_task(rules, process, process.0)?;
        self.unname(own, &named(rules, b"task")?, rules.reading)?;
        self.clear_process(rules, own)?;
        self.unname(all, &named(rules, &process.name())?, rules.reading)?;
        Ok(())
    }

    /// 長でないスレッド `thread` の、`/proc/<スレッド>` と `task/<スレッド>` を除く。
    pub(crate) fn discard_thread(&mut self, rules: &Rules, process: Process, thread: u32) -> Answer<()> {
        let absent = Failure::Broken("/proc に見せていないスレッド");
        let all = self.planted(rules, b"/proc")?.ok_or(absent)?;
        let name = named(rules, &Process(thread).name())?;
        let outer = self.directory(all)?.entry(&name).ok_or(absent)?;
        let task = named(rules, b"task")?;
        let alias = self.directory(outer)?.entry(&task).ok_or(absent)?;
        self.return_entries(alias);
        self.unname(outer, &task, rules.reading)?;
        self.clear_process(rules, outer)?;
        self.unname(all, &name, rules.reading)?;
        self.discard_task(rules, process, thread)
    }

    /// `/proc/<プロセス>/task` から、スレッド `thread` のディレクトリを除く。
    pub(crate) fn discard_task(&mut self, rules: &Rules, process: Process, thread: u32) -> Answer<()> {
        let absent = Failure::Broken("/proc に見せていないスレッド");
        let tasks = self.planted(rules, &[b"/proc/", process.name().as_slice(), b"/task"].concat())?.ok_or(absent)?;
        let name = named(rules, &Process(thread).name())?;
        let directory = self.directory(tasks)?.entry(&name).ok_or(absent)?;
        self.clear_process(rules, directory)?;
        self.unname(tasks, &name, rules.reading)?;
        Ok(())
    }

    /// プロセスかスレッドのディレクトリ `directory` の中身を全て除く。
    fn clear_process(&mut self, rules: &Rules, directory: NodeId) -> Answer<()> {
        let absent = Failure::Broken("プロセスのディレクトリの中身が無い");
        for descriptors in [named(rules, b"fd")?, named(rules, b"fdinfo")?] {
            let listed = self.directory(directory)?.entry(&descriptors).ok_or(absent)?;
            self.fill_directory(rules, listed, Identity { user: 0, group: 0 }, &[])?;
            self.drop_descriptors(listed);
            self.unname(directory, &descriptors, rules.reading)?;
        }
        for file in FILES.into_iter().chain([&b"setgroups"[..], &b"timens_offsets"[..]]) {
            self.unname(directory, &named(rules, file)?, rules.reading)?;
        }
        self.drop_namespaces(rules, directory)?;
        let network = named(rules, b"net")?;
        let listed = self.directory(directory)?.entry(&network).ok_or(absent)?;
        for file in NETWORK_FILES {
            self.unname(listed, &named(rules, file)?, rules.reading)?;
        }
        self.unname(directory, &network, rules.reading)?;
        Ok(())
    }
}

/// `text` の一つの名前。
pub(super) fn named(rules: &Rules, text: &[u8]) -> Answer<Name> {
    match parts(rules, text)?.pop() {
        Some(Step { part: Part::Named(name), .. }) => Ok(name),
        Some(_) | None => Err(Refusal::Invalid.into()),
    }
}
