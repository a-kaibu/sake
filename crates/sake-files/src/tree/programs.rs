//! 木の中の、動いているプログラムと、プロセスを見せる `/proc` の置き方。

use crate::descriptors::Unnamed;
use crate::shown::{outside_number, pipe_number};
use crate::tree::Held;
use crate::tree::descriptors::place_of_descriptor;
use crate::name::{Part, Step, parts};
use crate::processes::Process;
use crate::program::Program;
use crate::tree::{Body, Magic, NewBody, NodeId, OPEN_DIRECTORY, Origin, Tree};
use crate::{Answer, Case, Failure, Identity, Refusal, Rules};

/// `/proc` の列挙の中の、`net` の位置 (`.` と `..` の次)。
const NETWORK_PLACE: i64 = 2;
/// `sys` の位置。
const SYSTEM_PLACE: i64 = 3;
/// `/proc` の列挙の中の、`stat` の位置。
const STATISTICS_PLACE: i64 = 4;
/// `mounts` の位置。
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
/// `/proc` の列挙の中の、`self` の位置 (Linux の FIRST_PROCESS_ENTRY)。
const SELF_PLACE: i64 = 256;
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
            Body::File | Body::Link(_) | Body::Magic(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) => false,
        })
    }

    /// `/proc` に見せないプロセス `process` を覚える。
    pub(crate) fn overlook(&mut self, process: Process) {
        self.unseen.push(process);
    }

    /// `id` の中の名前 `text` が、この機械に無いと分かっている名前か: どのプロセスのものでもない番号と、動いていない syslog の
    /// 口 `/dev/log` と、無い IPv6 の表 (`/proc/<番号>/net` の `tcp6`・`udp6`・`raw6`・`if_inet6`)。`id` が `/proc` か `/dev` でなければ偽。名前が `id` に無いときに呼ぶ。
    pub(crate) fn names_nobody(&self, id: NodeId, text: &[u8]) -> Answer<bool> {
        if matches!(self.node(id)?.origin, Origin::Descriptors(_)) {
            return Ok(true);
        }
        if self.node(id)?.origin == Origin::Devices {
            return Ok(text == b"log");
        }
        if self.node(id)?.origin == Origin::Processes && matches!(text, b"tcp6" | b"udp6" | b"raw6" | b"if_inet6") {
            return Ok(true);
        }
        let numbered = !text.is_empty() && text.iter().all(u8::is_ascii_digit);
        Ok(numbered && self.lists_processes(id)? && !self.unseen.iter().any(|process| process.name() == text))
    }

    /// 名前が番号の順に並ぶディレクトリ (`/proc` と `fd`) か。
    pub(crate) fn numbered(&self, id: NodeId) -> Answer<bool> {
        Ok(matches!(self.node(id)?.origin, Origin::Descriptors(_)) || self.lists_processes(id)?)
    }

    /// `/proc` か `fd` を列挙するときの、位置が `at` 以上の初めの名前。位置は Linux の通りで、`/proc` は `self` の後にプロセスが番号の小さい順に並び、`fd` は記述子の番号の順。
    pub(crate) fn process_from(&self, id: NodeId, at: i64) -> Answer<Option<ProcessName>> {
        let entries = self.directory(id)?.hashed();
        let mut first = None;
        let mut before = i64::MAX;
        let mut index = 0;
        while let Some(((_, name), _)) = entries.get(index) {
            let place = if matches!(self.node(id)?.origin, Origin::Descriptors(_)) { place_of_descriptor(name.bytes())? } else { place_in_processes(name.bytes())? };
            if place >= at && place < before {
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
        if self.node(id)?.origin == Origin::User { Ok(()) } else { Err(Failure::Unmeasured(Case::Processes)) }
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
        let mut places = Vec::new();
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

    /// `process` の動かしているプログラムの名前。名前が外れていれば、外れたときの名前と ` (deleted)`。
    ///
    /// # 契約
    /// - 拒む: まだ始めていないか、もう終わっていれば `Refusal::NoEntry`
    /// - 後: 根からの名前 @test(running_programs_match_linux)
    fn program_path(&self, process: Process) -> Answer<Vec<u8>> {
        self.reference_path(self.program(process)?)
    }

    /// 引いた名前 `program` の、根からの名前。
    pub(super) fn reference_path(&self, program: &Program) -> Answer<Vec<u8>> {
        let mut path = self.way(program.parent, true)?;
        if path != b"/" {
            path.push(b'/');
        }
        path.extend_from_slice(program.name.bytes());
        if program.gone {
            path.extend_from_slice(b" (deleted)");
        }
        Ok(path)
    }

    /// `magic` の指す先の名前。
    ///
    /// # 契約
    /// - 拒む: プロセスがプログラムを動かしていなければ `Refusal::NoEntry`
    /// - 後: 今のプロセスの番号か、プログラムの根からの名前 @test(running_programs_match_linux)
    pub(crate) fn pointed(&self, magic: Magic) -> Answer<Vec<u8>> {
        match magic {
            Magic::Current => Ok(self.process.name()),
            Magic::Program(process) => self.program_path(process),
            Magic::Place(process) => {
                let place = self.place(process)?;
                let mut path = self.way(place, true)?;
                if self.is_nameless(place)? {
                    path.extend_from_slice(b" (deleted)");
                }
                Ok(path)
            }
            Magic::Root => Ok(b"/".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Pipe(id))) => Ok(format!("pipe:[{}]", pipe_number(id)).into_bytes()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Outside { number, .. })) => Ok(format!("pipe:[{}]", outside_number(number)).into_bytes()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Socket(id))) => Ok(format!("socket:[{}]", pipe_number(id)).into_bytes()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Counter)) => Ok(b"anon_inode:[eventfd]".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Watcher)) => Ok(b"anon_inode:[eventpoll]".to_vec()),
            Magic::Descriptor(Held::Node { node, description }) => {
                if self.is_directory(node)? {
                    let mut path = self.way(node, true)?;
                    if self.is_nameless(node)? {
                        path.extend_from_slice(b" (deleted)");
                    }
                    Ok(path)
                } else {
                    self.reference_path(self.opening(description).ok_or(Failure::Broken("開いたものを引いた名前が無い"))?)
                }
            }
        }
    }

    /// `/proc` からプロセス `process` を除く。
    pub(crate) fn hide(&mut self, rules: &Rules, process: Process) -> Answer<()> {
        let absent = Failure::Broken("/proc に見せていないプロセス");
        let name = |text: &[u8]| match parts(rules, text)?.pop() {
            Some(Step { part: Part::Named(name), .. }) => Ok(name),
            Some(_) | None => Err(absent),
        };
        let (shown, number) = (name(b"proc")?, name(&process.name())?);
        self.fill_descriptors(rules, process, Identity { user: 0, group: 0 }, &[])?;
        self.drop_descriptors(process);
        let files = [name(b"fd")?, name(b"exe")?, name(b"cwd")?, name(b"root")?, name(b"cmdline")?, name(b"stat")?, name(b"mounts")?, name(b"comm")?, name(b"environ")?, name(b"status")?, name(b"maps")?];
        let all = self.directory(Tree::ROOT)?.entry(&shown).ok_or(absent)?;
        let own = self.directory(all)?.entry(&number).ok_or(absent)?;
        for file in &files {
            self.unname(own, file, rules.reading)?;
        }
        let network = name(b"net")?;
        let listed = self.directory(own)?.entry(&network).ok_or(absent)?;
        for file in &[name(b"tcp")?, name(b"udp")?, name(b"raw")?, name(b"unix")?, name(b"route")?, name(b"dev")?] {
            self.unname(listed, file, rules.reading)?;
        }
        self.unname(own, &network, rules.reading)?;
        self.unname(all, &number, rules.reading)?;
        Ok(())
    }
}
