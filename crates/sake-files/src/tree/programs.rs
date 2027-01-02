//! 木の中の、動いているプログラムと、プロセスを見せる `/proc` の置き方。

mod pointed;

use crate::{Answer, Case, Failure, Identity, Refusal, Rules};
use crate::name::{Part, parts, Step};
use crate::processes::Process;
use crate::program::Program;
use crate::tree::{Body, NewBody, NodeId, OPEN_DIRECTORY, Origin, Tree};
use crate::tree::descriptors::place_of_descriptor;

/// `/proc` の列挙の中の、`net`・`sys`・`stat`・`mounts` の位置 (`net` は `.` と `..` の次)。
const NETWORK_PLACE: i64 = 2;
const SYSTEM_PLACE: i64 = 3;
const STATISTICS_PLACE: i64 = 4;
const MOUNTS_PLACE: i64 = 5;
/// `uptime`・`cpuinfo`・`loadavg`・`meminfo` の位置。Linux はプロセスでない名前を、長さの順、同じ長さはバイトの順に並べる。
const UPTIME_PLACE: i64 = 6;
const PROCESSORS_PLACE: i64 = 7;
const LOAD_PLACE: i64 = 8;
const MEMORY_PLACE: i64 = 9;
/// `modules`・`version`・`partitions`・`filesystems` の位置。
const MODULES_PLACE: i64 = 10;
const VERSION_PLACE: i64 = 11;
const PARTITIONS_PLACE: i64 = 12;
const FILESYSTEMS_PLACE: i64 = 13;
/// `vmstat`・`sysvipc`・`locks`・`bus` の位置。
const PAGING_PLACE: i64 = 14;
const LISTINGS_PLACE: i64 = 15;
const LOCKS_PLACE: i64 = 16;
const BUS_PLACE: i64 = 17;
/// `/proc` の列挙の中の、`self` と `thread-self` の位置 (Linux の FIRST_PROCESS_ENTRY とその次)。
const SELF_PLACE: i64 = 256;
const THREAD_SELF_PLACE: i64 = 257;
/// 番号 0 のプロセスの位置 (Linux の TGID_OFFSET)。
const PROCESS_PLACE: i64 = 258;

/// `/proc` の列挙の中の名前一つ。
pub(crate) struct ProcessName {
    pub(crate) place: i64,
    pub(crate) name: Vec<u8>,
    pub(crate) node: NodeId,
}

/// `/proc` の中の名前 `text` の位置。
fn place_in_processes(text: &[u8]) -> Answer<i64> {
    if text == b"self" {
        return Ok(SELF_PLACE);
    }
    if text == b"thread-self" {
        return Ok(THREAD_SELF_PLACE);
    }
    // (プロセスでない名前は、Linux では `self` より前に並ぶ)
    match text {
        b"net" => return Ok(NETWORK_PLACE),
        b"sys" => return Ok(SYSTEM_PLACE),
        b"stat" => return Ok(STATISTICS_PLACE),
        b"mounts" => return Ok(MOUNTS_PLACE),
        b"uptime" => return Ok(UPTIME_PLACE),
        b"cpuinfo" => return Ok(PROCESSORS_PLACE),
        b"loadavg" => return Ok(LOAD_PLACE),
        b"meminfo" => return Ok(MEMORY_PLACE),
        b"modules" => return Ok(MODULES_PLACE),
        b"version" => return Ok(VERSION_PLACE),
        b"partitions" => return Ok(PARTITIONS_PLACE),
        b"filesystems" => return Ok(FILESYSTEMS_PLACE),
        b"vmstat" => return Ok(PAGING_PLACE),
        b"sysvipc" => return Ok(LISTINGS_PLACE),
        b"locks" => return Ok(LOCKS_PLACE),
        b"bus" => return Ok(BUS_PLACE),
        _ => {}
    }
    let unknown = Failure::Broken("/proc の知らない名前");
    let Ok(text) = std::str::from_utf8(text) else { return Err(unknown) };
    let Ok(number) = text.parse::<u32>() else { return Err(unknown) };
    Ok(PROCESS_PLACE.saturating_add(number.into()))
}

impl Tree {
    /// 権限を確かめずに、根からの名前 `path` のものを置く。途中に無いディレクトリは、`above` の持つ、誰でもたどれるものを作る。
    pub(crate) fn plant(&mut self, rules: &Rules, path: &[u8], body: NewBody, above: Identity, owner: Identity, mode: u16) -> Answer<Program> {
        let mut rest = parts(rules, path)?;
        let mut at = Tree::ROOT;
        while let Some(Step { part, .. }) = rest.pop() {
            let name = match part {
                Part::Here => continue,
                Part::Up => {
                    at = self.parent(at)?;
                    continue;
                }
                Part::Long => return Err(Refusal::TooLong.into()),
                Part::Named(name) => name,
            };
            let there = self.directory(at)?.entry(&name);
            at = match there {
                Some(_) if rest.is_empty() => return Err(Refusal::Exists.into()),
                Some(id) => id,
                None if rest.is_empty() => {
                    let node = self.add((at, name.clone()), body, owner, mode)?;
                    return Ok(Program { node, parent: at, name, gone: false });
                }
                None => self.add((at, name), NewBody::Directory, above, OPEN_DIRECTORY)?,
            };
        }
        Err(Refusal::Exists.into())
    }

    /// カーネルが作ったものにする。
    pub(crate) fn belong_to_system(&mut self, id: NodeId, origin: Origin) -> Answer<()> {
        self.node_mut(id)?.origin = origin;
        Ok(())
    }

    /// `/proc` のディレクトリそのものか。
    pub(crate) fn lists_processes(&self, id: NodeId) -> Answer<bool> {
        let node = self.node(id)?;
        if node.origin != Origin::Processes {
            return Ok(false);
        }
        Ok(match &node.body {
            Body::Directory(directory) => directory.parent == Tree::ROOT,
            Body::File | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => false,
        })
    }

    /// `/proc` に見せないプロセス `process` を覚える。
    pub(crate) fn overlook(&mut self, process: Process) {
        self.unseen.push(process);
    }

    /// `id` の中の名前 `text` が、この機械に無いと分かっている名前か: どのプロセスのものでもない番号と、動いていない syslog の
    /// 口 `/dev/log` と、物理メモリの口を持たないカーネルに無い `/dev/mem` と、FIPS を持たないカーネルに無い `/proc/sys/crypto` と、LSM を持たないカーネルに無い `/proc/<番号>/attr` と、無い `/sys` の下の名前 (この機械の持つものは置いたものだけ) と、無い IPv6 の表 (`/proc/<番号>/net` の `tcp6`・`udp6`・`raw6`・`if_inet6`) と、この機械の作りに無い `/proc` の下の名前 (`sysinfo`・`efi`・`xen`・`device-tree`・`iSeries`・`vz`・`bus/pci`)。`id` が `/proc` の下か `/dev` でなければ偽。名前が `id` に無いときに呼ぶ。
    pub(crate) fn names_nobody(&self, id: NodeId, text: &[u8]) -> Answer<bool> {
        if matches!(self.node(id)?.origin, Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Threads | Origin::System) {
            return Ok(true);
        }
        // (`task/<番号>` の中に `task` は無い)
        if self.node(id)?.origin == Origin::Thread {
            return Ok(matches!(text, b"task" | b"ctty" | b"attr"));
        }
        if self.node(id)?.origin == Origin::Devices {
            return Ok(matches!(text, b"log" | b"mem"));
        }
        // (FIPS を持たない作りのカーネルには、`/proc/sys/crypto` が無い)
        if self.node(id)?.origin == Origin::Settings {
            return Ok(text == b"crypto");
        }
        if self.node(id)?.origin == Origin::Processes && matches!(text, b"version_signature" | b"tcp6" | b"udp6" | b"raw6" | b"if_inet6" | b"ctty" | b"attr" | b"sysinfo" | b"device-tree" | b"xen" | b"efi" | b"iSeries" | b"vz" | b"pci") {
            return Ok(true);
        }
        let numbered = !text.is_empty() && text.iter().all(u8::is_ascii_digit);
        Ok(numbered && self.lists_processes(id)? && !self.unseen.iter().any(|process| process.name() == text))
    }

    /// 名前が番号の順に並ぶディレクトリ (`/proc` と `fd`) か。
    pub(crate) fn numbered(&self, id: NodeId) -> Answer<bool> {
        Ok(matches!(self.node(id)?.origin, Origin::Descriptors(_) | Origin::Details(_) | Origin::Threads) || self.lists_processes(id)?)
    }

    /// 列挙するディレクトリ `id` の中の名前 `text` の位置。並ばない名前 (`/proc` の長でないスレッド) なら `None`。
    fn place_listed(&self, id: NodeId, text: &[u8]) -> Answer<Option<i64>> {
        if matches!(self.node(id)?.origin, Origin::Descriptors(_) | Origin::Details(_) | Origin::Threads) {
            return place_of_descriptor(text).map(Some);
        }
        if self.lists_processes(id)? && self.is_thread_name(text) {
            return Ok(None);
        }
        place_in_processes(text).map(Some)
    }

    /// `/proc` か `fd` を列挙するときの、位置が `at` 以上の初めの名前。位置は Linux の通りで、`/proc` は `self` の後にプロセスが番号の小さい順に並び、`fd` は記述子の番号の順。
    pub(crate) fn process_from(&self, id: NodeId, at: i64) -> Answer<Option<ProcessName>> {
        let entries = self.directory(id)?.hashed();
        let mut first = None;
        let mut before = i64::MAX;
        let mut index = 0;
        while let Some(((_, name), _)) = entries.get(index) {
            if let Some(place) = self.place_listed(id, name.bytes())?
                && place >= at
                && place < before
            {
                before = place;
                first = Some(index);
            }
            index = index.saturating_add(1);
        }
        let Some(index) = first else { return Ok(None) };
        Ok(entries.get(index).map(|((_, name), node)| ProcessName { place: before, name: name.bytes().to_vec(), node: *node }))
    }

    /// カーネルがプロセスを見せるために作ったものでないことを確かめる。
    pub(crate) fn plain(&self, id: NodeId) -> Answer<()> {
        if matches!(self.node(id)?.origin, Origin::User | Origin::Shared) { Ok(()) } else { Err(Failure::Unmeasured(Case::Processes)) }
    }

    /// 並びを答えるディレクトリか確かめる。`/proc` と `/dev` の下は、値を持つ名前だけを並べる。
    pub(crate) fn listable(&self, id: NodeId) -> Answer<()> {
        match self.node(id)?.origin {
            Origin::User | Origin::Shared | Origin::Devices | Origin::Processes | Origin::Settings | Origin::NamespaceLinks | Origin::Namespaces | Origin::Threads | Origin::Thread | Origin::System => Ok(()),
            Origin::Descriptors(_) | Origin::Details(_) => Err(Failure::Unmeasured(Case::Processes)),
        }
    }

    /// `id` が `/dev/shm` の tmpfs の中か。
    pub(crate) fn is_shared(&self, id: NodeId) -> Answer<bool> {
        Ok(self.node(id)?.origin == Origin::Shared)
    }

    /// `id` が、`parent` の下に繋いだ所の根か。
    pub(crate) fn is_mount_point(&self, parent: NodeId, id: NodeId) -> Answer<bool> {
        Ok(self.is_shared(id)? && !self.is_shared(parent)?)
    }

    /// 今のスレッド。
    pub(crate) const fn thread(&self) -> u32 {
        self.thread
    }

    /// 今のプロセス。
    pub(crate) const fn process(&self) -> Process {
        self.process
    }

    /// 今のプロセスを替える。`/proc/self` は `process` を指す。
    pub(crate) const fn enter(&mut self, process: Process) {
        self.process = process;
    }

    /// プロセス `process` の今のディレクトリ。
    ///
    /// # 契約
    /// - 拒む: もう終わっていれば `Refusal::NoEntry`
    /// - 後: 移った先 @test(processes_behave_like_linux)
    pub(crate) fn place(&self, process: Process) -> Answer<NodeId> {
        self.places.get(&process).copied().ok_or(Failure::Refused(Refusal::NoEntry))
    }

    /// 今のプロセスの今のディレクトリ。
    pub(crate) fn current(&self) -> Answer<NodeId> {
        self.places.get(&self.process).copied().ok_or(Failure::Broken("今のプロセスの居る所が無い"))
    }

    /// `process` の今のディレクトリを `place` にする。`None` なら、プロセスは終わっている。前の場所を使い終える。
    pub(crate) fn stand(&mut self, process: Process, place: Option<NodeId>) -> Answer<Option<NodeId>> {
        let before = match place {
            Some(place) => {
                self.hold(place);
                self.places.insert(process, place)
            }
            None => self.places.remove(&process),
        };
        let Some(before) = before else { return Ok(None) };
        self.release(before)
    }

    /// プロセスの居る所。
    pub(crate) fn places(&self) -> Vec<NodeId> {
        let mut places: Vec<NodeId> = self.roots().collect();
        for place in self.places.values() {
            places.push(*place);
        }
        places
    }

    /// プロセスの動かしているプログラム。
    pub(crate) fn program(&self, process: Process) -> Answer<&Program> {
        self.programs.get(&process).ok_or(Failure::Refused(Refusal::NoEntry))
    }

    /// どれかのプロセスの動かしているプログラムのファイルか。
    pub(crate) fn runs(&self, id: NodeId) -> bool {
        self.programs.values().any(|program| program.node == id)
    }

    /// 動いているプログラムの使っているもの。
    pub(crate) fn running(&self) -> Vec<NodeId> {
        let mut used = Vec::new();
        for program in self.programs.values() {
            used.extend(program.uses());
        }
        used
    }

    /// `process` のプログラムを `program` にし、前のプログラムを使い終える。`None` なら、プロセスは終わっている。
    pub(crate) fn run(&mut self, process: Process, program: Option<Program>) -> Answer<Option<NodeId>> {
        let before = match program {
            Some(program) => {
                self.hold(program.node);
                self.hold(program.parent);
                self.programs.insert(process, program)
            }
            None => self.programs.remove(&process),
        };
        let Some(before) = before else { return Ok(None) };
        self.release(before.parent)?;
        self.release(before.node)
    }

}
