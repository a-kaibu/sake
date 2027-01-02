//! `/proc` の内容を作る。

mod locklist;

use sake_linux_core::inotify;
use sake_mem::guest::len64;
use sake_files::{SocketLink, Fixed, IdFile, Ipc, Told, Transport};
use sake_linux_core::ipc::listing;
use sake_process::space::Object;
use sake_files::InternetRow;
use sake_linux_core::userns::Global;
use sake_linux_core::userns::table::{Side, Touching};
use sake_files::store::Store;
use sake_linux_core::{netlink, limits, net, cmdline, cpuinfo, volume};
use crate::calls::{self, ToldRead};
use crate::disk::Disk;
use super::init;
use sake_linux_core::system::{self, Counted};
use sake_linux_core::stat::{Activity, Life};
use sake_linux_core::status::self;
use sake_linux_core::schedule::Exit;
use crate::end::{End, Unsupported, state};
use sake_files::Detail;
use crate::calls::files::CLOSE_ON_EXEC;
use crate::calls::stat::shown_inode;
use crate::machine::Machine;
use crate::errno::Errno;
use crate::signals::Signals;
use crate::thread::{ProcessState, Thread};
use sake_linux_core::timens::{self, Shift};

use super::options::{Clocks, Memories};
use super::report::{report, describe, told_activity, Seen};
use crate::run::table::{Placed, Run, Slot, Task, View};
use super::{Processes, exit, failure, broken};

/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// スレッド `thread` の見る、起動からの時計のずれ。
pub(super) fn boot_shift<S: Store>(disk: &Disk<S>, thread: u32) -> Shift {
    disk.times.offsets(thread).of(timens::Clock::Boottime)
}

impl<M: Machine> Processes<M> {
    /// `task` の読む `/proc/<番号>` のファイルの内容を写して、戻す答えを返す。引数の並びは読むたびに今のメモリから作り、様子の一行は
    /// 先頭から読むときに作って、続きはその写しを読む。
    ///
    /// # 契約
    /// - 拒む: 持ち主がもう居なければ ESRCH、書く先に触れられなければ EFAULT
    /// - 後: 写した長さ。終わって受け取られていないプロセスの引数の並びは 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, disk, task — 写した後で止まる
    pub(super) fn tell<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>, read: ToldRead, clocks: Clocks) -> Result<u64, End> {
        let ToldRead { fd, told, from, at, count, advances } = read;
        if !M::ABI.reaches(at, count) {
            return Ok(failure(Errno::BadAddress));
        }
        let asked = cmdline::Part { at: from, count };
        let piece = match told {
            Told::Arguments(process) => {
                let Some((area, arguments)) = self.arguments(memories, task, self.process_behind(task, process.0))? else { return Ok(failure(Errno::NoProcess)) };
                cmdline::piece(&area, arguments, asked).to_vec()
            }
            Told::AddressSpace(_) => return Err(state("mem の読み書きは内容を作らない")),
            Told::Environment(process) => {
                let Some((area, arguments)) = self.arguments(memories, task, self.process_behind(task, process.0))? else { return Ok(failure(Errno::NoProcess)) };
                cmdline::environment(&area, arguments, asked).to_vec()
            }
            Told::Name(_) | Told::Status(_) | Told::Report(_) | Told::Mounts(..) | Told::Maps(_) | Told::AuxiliaryVector(_) | Told::Descriptor(..) | Told::Sizes(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::Listed(_) | Told::Paging | Told::Locks | Told::LocalSockets | Told::IdMap(..) | Told::TimeOffsets(_) | Told::Fixed(_) => {
                if from == 0 || disk.files.kept(fd).is_none() {
                    let Some(line) = self.text(memories, task, disk, told, clocks)? else { return Ok(failure(Errno::NoProcess)) };
                    disk.files.keep(fd, line).map_err(broken)?;
                }
                let Some(text) = disk.files.kept(fd) else { return Err(state("写したはずの内容が無い")) };
                cmdline::part(text, asked).to_vec()
            }
        };
        let written = memories.of(task.placed.process)?.copy_out(at, &piece)?;
        if written == 0 && !piece.is_empty() {
            return Ok(failure(Errno::BadAddress));
        }
        let written = len64(written);
        if advances {
            disk.files.told_passed(fd, written).map_err(broken)?;
        }
        Ok(written)
    }

    /// 読むときに内容の全体を作るファイルの内容。居ないプロセスのものは `None`。
    pub(super) fn text<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>, told: Told, clocks: Clocks) -> Result<Option<Vec<u8>>, End> {
        Ok(match told {
            Told::Arguments(_) | Told::Environment(_) | Told::AddressSpace(_) => return Err(state("引数と環境の並びと mem は全体を作らない")),
            Told::Name(process) => self.name(task, process.0),
            Told::Status(process) => self.line(memories, task, disk, process.0)?,
            Told::Report(process) => self.report_on(memories, task, disk, process.0)?,
            Told::Descriptor(process, fd) => Self::descriptor(disk, sake_files::Process(self.process_behind(task, process.0)), fd)?,
            Told::AuxiliaryVector(process) => self.auxiliary(memories, task, self.process_behind(task, process.0))?,
            Told::Maps(process) => self.maps(memories, task, disk, self.process_behind(task, process.0))?,
            Told::Sizes(process) => self.statm(memories, task, self.process_behind(task, process.0))?,
            Told::Mounts(_, list) => {
                let root = disk.files.volume(sake_files::Path::here(b"/")).map_err(broken)?;
                Some(calls::volume::listed(list, root))
            }
            Told::IdMap(process, file) => Some(id_file(disk, Touching { actor: task.process.number(), target: self.process_behind(task, process.0) }, file)),
            Told::TimeOffsets(process) => Some(disk.times.offsets_for_children(self.process_behind(task, process.0)).listed()),
            Told::Processors => Some(cpuinfo::cpuinfo(&self.machine.processor())),
            Told::Memory => Some(self.usage(memories, task, disk)?.meminfo()),
            Told::Locks => Some(locklist::proc_locks(disk)?),
            Told::Paging => Some(self.usage(memories, task, disk)?.vmstat()),
            Told::Listed(list) => Some(self.listed(memories, task, disk, list)?),
            Told::Uptime => Some(system::uptime(system::Ran { uptime: clocks.uptime, busy: self.busy, shift: boot_shift(disk, task.thread) })),
            Told::Statistics => {
                let waiting = self.tasks.count(|run, _| run == Run::Suspended);
                let counted = Counted {
                    uptime: clocks.uptime,
                    busy: self.busy,
                    niced: self.niced,
                    // (起動した時刻は、起動からの時計が進んで見える分だけ前)
                    booted: boot_shift(disk, task.thread).host(clocks.booted.saturating_mul(SECOND)) / SECOND,
                    switches: self.switches,
                    started: self.spawned,
                    running: self.active().saturating_add(1).saturating_sub(waiting),
                    blocked: waiting,
                };
                Some(system::statistics(&counted))
            }
            Told::LocalSockets => {
                let open = disk.files.sockets();
                let mut sockets = Vec::with_capacity(open.len());
                for row in &open {
                    let link = match row.link {
                        SocketLink::Alone => net::Link::Alone,
                        SocketLink::Joined => net::Link::Joined,
                        SocketLink::Cut => net::Link::Cut,
                        SocketLink::Message { referrers, established } => net::Link::Message { referrers, established },
                    };
                    sockets.push(net::Row { kind: calls::socket_kind(row.kind), inode: row.inode, link, listening: row.listening, name: &row.name });
                }
                Some(net::local(&sockets))
            }
            Told::Fixed(Fixed::Tcp) => Some(net::tcp(&rows(disk, task.process.number(), Transport::Stream))),
            Told::Fixed(Fixed::Udp) => Some(net::udp(&rows(disk, task.process.number(), Transport::Datagram))),
            Told::Fixed(Fixed::Raw) => Some(net::RAW.to_vec()),
            // (ブロック装置が一つも無ければ、本物の Linux は `partitions` の見出しも書かない)
            Told::Fixed(Fixed::Modules | Fixed::Partitions) => Some(Vec::new()),
            Told::Fixed(Fixed::Version) => Some(system::version(calls::RELEASE, calls::BUILD)),
            Told::Fixed(Fixed::Filesystems) => Some(volume::filesystems()),
            // (汚れは無く、記憶の約束しすぎの方針は Linux の始めの値の 0: 目安で判断する)
            Told::Fixed(Fixed::Tainted | Fixed::Overcommit | Fixed::CpuList | Fixed::Index) => Some(b"0\n".to_vec()),
            Told::Fixed(Fixed::LogRestriction | Fixed::CpuMask) => Some(b"1\n".to_vec()),
            Told::Fixed(Fixed::NodeName) => Some(system::name_setting(&disk.host_names(task.thread).node)),
            Told::Fixed(Fixed::DomainName) => Some(system::name_setting(&disk.host_names(task.thread).domain)),
            Told::Fixed(Fixed::SystemName) => Some(system::setting(calls::SYSTEM_NAME)),
            Told::Fixed(Fixed::Release) => Some(system::setting(calls::RELEASE)),
            Told::Fixed(Fixed::Build) => Some(system::setting(calls::BUILD)),
            // (CPU が 32 個までのカーネルの、番号の上限の初めの値)
            Told::Fixed(Fixed::MostProcesses) => Some(b"32768\n".to_vec()),
            Told::Fixed(Fixed::ControlGroups) => Some(b"0::/\n".to_vec()),
            Told::Fixed(Fixed::GroupLimit) => Some(format!("{}\n", limits::SUPPLEMENTARY_GROUPS_MAX).into_bytes()),
            Told::Fixed(Fixed::MostEvents) => Some(format!("{}\n", inotify::MOST_EVENTS).into_bytes()),
            Told::Fixed(Fixed::MostInstances) => Some(format!("{}\n", inotify::MOST_INSTANCES).into_bytes()),
            Told::Fixed(Fixed::Nothing) => Some(b"\n".to_vec()),
            Told::Fixed(Fixed::LocalDistance) => Some(b"10\n".to_vec()),
            Told::Fixed(Fixed::ByteOrder) => Some(b"little\n".to_vec()),
            Told::Fixed(Fixed::MostWatches) => Some(format!("{}\n", inotify::MOST_WATCHES).into_bytes()),
            Told::Fixed(Fixed::Routes) => Some(net::ROUTES.to_vec()),
            Told::Fixed(Fixed::Devices) => Some(net::devices(netlink::interfaces(disk.files.network_source()).iter().map(|interface| interface.name))),
            Told::Load => {
                let total = len64(self.tasks.len()).saturating_add(1);
                Some(system::loadavg(self.load.levels(), system::Tasks { runnable: self.active().saturating_add(1), total, last: self.next.saturating_sub(1) }))
            }
        })
    }

    /// プロセス `process` の `/proc/<番号>/stat` の一行。居なければ `None`。
    pub(super) fn line<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        // (先に終わった長の終了コードは、プロセスが終わるまで親に伝わらない)
        let seen = (disk, boot_shift(disk, task.thread));
        let ended = |departed: &Thread, held: &ProcessState, threads: u64| report(seen, (departed, held.number()), held, &Signals::default(), Life::Ended(Exit::Code(0)), threads);
        if let Some((view, activity)) = self.lesser(task, process) {
            return Self::living(memories, seen, (&view, process), activity).map(Some);
        }
        if process == task.process.number() {
            return match self.leading(task) {
                Some((view, activity)) => Self::living(memories, seen, (&view, process), activity).map(Some),
                None => Ok(task.process.departed.as_ref().map(|departed| ended(departed, &task.process, self.tasks.population(process).saturating_add(2)))),
            };
        }
        match self.tasks.get(process) {
            None => Ok((process == init::INIT).then(init::line)),
            Some(Slot::Zombie(zombie)) => Ok(Some(report(seen, (&zombie.own, process), &zombie.process, &zombie.signals, Life::Ended(exit(&zombie.end)?), 1))),
            Some(Slot::Live(live)) if let Some(departed) = &live.state.departed => Ok(Some(ended(departed, &live.state, self.tasks.population(process)))),
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                let (state, entry) = self.tasks.thread(leader).ok_or(crate::end::state("スレッドの無いプロセス"))?;
                Self::living(memories, seen, (&entry.view(state, self.tasks.population(process)), process), entry.activity()).map(Some)
            }
        }
    }

    /// 番号 `process` の `status` の内容。居なければ `None`。
    pub(super) fn report_on<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, process: u32) -> Result<Option<Vec<u8>>, End> {
        // (残っているシグナルの数は、利用者ごとに数える)
        let user = task.own.user();
        let mut queued = len64(task.signals.queued(&task.process.handlers));
        queued = queued.saturating_add(self.tasks.queued_by(user));
        let ended = |departed: &Thread, held: &ProcessState, threads: u64| describe((departed, held.number()), held, &Signals::default(), status::Life::Ended, (queued, threads), Seen::of(disk, task.process.number(), held.number()));
        if let Some((view, activity)) = self.lesser(task, process) {
            return Self::reported(memories, (&view, process), disk, told_activity(activity), (queued, task.process.number())).map(Some);
        }
        if process == task.process.number() {
            return match self.leading(task) {
                Some((view, activity)) => Self::reported(memories, (&view, process), disk, told_activity(activity), (queued, task.process.number())).map(Some),
                None => Ok(task.process.departed.as_ref().map(|departed| ended(departed, &task.process, self.tasks.population(process).saturating_add(2)))),
            };
        }
        match self.tasks.get(process) {
            None => Ok((process == init::INIT).then(init::described)),
            Some(Slot::Zombie(zombie)) => Ok(Some(describe((&zombie.own, process), &zombie.process, &zombie.signals, status::Life::Ended, (queued, 1), Seen::of(disk, task.process.number(), process)))),
            Some(Slot::Live(live)) if let Some(departed) = &live.state.departed => Ok(Some(ended(departed, &live.state, self.tasks.population(process)))),
            Some(Slot::Live(_) | Slot::Lent(_)) => {
                let leader = self.tasks.leader(process).ok_or(state("スレッドの無いプロセス"))?;
                let (held, entry) = self.tasks.thread(leader).ok_or(state("スレッドの無いプロセス"))?;
                Self::reported(memories, (&entry.view(held, self.tasks.population(process)), process), disk, told_activity(entry.activity()), (queued, task.process.number())).map(Some)
            }
        }
    }

    /// 終わっていないプロセス `task` の `status` の内容。
    pub(super) fn reported<S: Store>(memories: &mut Memories<'_, M::Region>, (task, number): (&View<'_, M::Cpu>, u32), disk: &Disk<S>, activity: status::Activity, (queued, reader): (u64, u32)) -> Result<Vec<u8>, End> {
        let process = task.process.number();
        let Some((umask, descriptors)) = disk.files.holdings(sake_files::Process(process)) else { return Err(state("生きているプロセスの記述子の表が無い")) };
        let (sizes, text) = memories.of(task.placed.process)?.sizes()?;
        let activity = if task.process.job.halted().is_some() { status::Activity::Stopped } else { activity };
        let life = status::Life::Alive { activity, umask, descriptors, sizes, text };
        Ok(describe((task.own, number), task.process, task.signals, life, (queued, task.threads), Seen::of(disk, reader, process)))
    }

    /// 終わっていないプロセス `task` の一行。
    pub(super) fn living<S: Store>(memories: &mut Memories<'_, M::Region>, seen: (&Disk<S>, Shift), (task, number): (&View<'_, M::Cpu>, u32), activity: Activity) -> Result<Vec<u8>, End> {
        let memory = memories.of(task.placed.process)?.measures()?;
        let activity = if task.process.job.halted().is_some() { Activity::Stopped } else { activity };
        Ok(report(seen, (task.own, number), task.process, task.signals, Life::Alive(activity, memory), task.threads))
    }

    /// `placed` の引数の文字列のあった所 ([`ProcessMemory::argument_strings`])。
    pub(super) fn argument_strings(memories: &mut Memories<'_, M::Region>, placed: &Placed<M::Cpu>) -> Result<(Vec<u8>, usize), End> {
        memories.of(placed.process)?.argument_strings()
    }
}

/// プロセス `reader` が読む、プロセス `target` の番号の対応のファイル。
fn id_file<S: Store>(disk: &Disk<S>, touching: Touching, file: IdFile) -> Vec<u8> {
    let target = touching.target;
    match file {
        IdFile::Users => disk.users.read_map(touching, Side::User),
        IdFile::Groups => disk.users.read_map(touching, Side::Group),
        IdFile::Setgroups => if disk.users.allows_setgroups(target) { b"allow\n".to_vec() } else { b"deny\n".to_vec() },
    }
}

impl<M: Machine> Processes<M> {
    /// プロセス `process` の記述子 `fd` の `fdinfo`。開いていなければ `None`。
    fn descriptor<S: Store>(disk: &Disk<S>, process: sake_files::Process, fd: i32) -> Result<Option<Vec<u8>>, End> {
        let details = match disk.files.detail(process, fd).map_err(broken)? {
            Detail::Closed => return Ok(None),
            Detail::Untold => return Err(End::Unsupported(Unsupported::DescriptorDetails)),
            Detail::Plain(details) => details,
        };
        let inode = shown_inode(&details.shown);
        let close = if details.close_on_exec { CLOSE_ON_EXEC } else { 0 };
        let flags = calls::status_word(M::ABI, details.opened) | close;
        let mount = volume::mount_number(calls::volume::mount(details.mounted));
        Ok(Some(status::fdinfo(status::Opening { position: details.offset, flags, mount, inode })))
    }

    /// `/proc/sysvipc` の下の一覧。読むスレッドの IPC の名前空間のもの。
    fn listed<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, list: Ipc) -> Result<Vec<u8>, End> {
        let namespace = self.ipc.of(task.thread);
        let view = disk.users.view(task.process.number());
        Ok(match list {
            Ipc::Messages => listing::messages(&namespace.messages, view),
            Ipc::Semaphores => listing::semaphores(&namespace.semaphores, view),
            Ipc::Segments => {
                let memory = memories.of(task.placed.process)?;
                listing::segments(&namespace.segments, view, |backing| memory.space.sparse_resident(Object::Segment(backing.0)))
            }
        })
    }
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
