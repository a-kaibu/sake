//! 指す先の文字列と、隠し。

use crate::{Answer, Failure, Identity, Rules};
use crate::descriptors::Unnamed;
use crate::name::{Part, parts, Step};
use crate::processes::Process;
use crate::program::Program;
use crate::shown::{outside_number, pipe_number};
use crate::tree::{Body, Held, Magic, Tree};

impl Tree {
    /// `process` の動かしているプログラムの名前。名前が外れていれば、外れたときの名前と ` (deleted)`。
    ///
    /// # 契約
    /// - 拒む: まだ始めていないか、もう終わっていれば `Refusal::NoEntry`
    /// - 後: 根からの名前 @test(running_programs_match_linux)
    pub(super) fn program_path(&self, process: Process) -> Answer<Vec<u8>> {
        self.reference_path(self.program(process)?)
    }

    /// 引いた名前 `program` の、根からの名前。
    pub(in crate::tree) fn reference_path(&self, program: &Program) -> Answer<Vec<u8>> {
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
            Magic::Namespace(namespace) => Ok(namespace.text()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Pipe(id))) => Ok(format!("pipe:[{}]", pipe_number(id)).into_bytes()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Outside { number, .. })) => Ok(format!("pipe:[{}]", outside_number(number)).into_bytes()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Socket(id))) => Ok(format!("socket:[{}]", pipe_number(id)).into_bytes()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Counter)) => Ok(b"anon_inode:[eventfd]".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Alarm)) => Ok(b"anon_inode:[timerfd]".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Signals)) => Ok(b"anon_inode:[signalfd]".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Watcher)) => Ok(b"anon_inode:[eventpoll]".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Notifier)) => Ok(b"anon_inode:inotify".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Ring(_))) => Ok(b"anon_inode:[io_uring]".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Process)) => Ok(b"anon_inode:[pidfd]".to_vec()),
            Magic::Descriptor(Held::Unnamed(Unnamed::Listener)) => Ok(b"anon_inode:seccomp notify".to_vec()),
            Magic::Descriptor(Held::Node { node, description }) => {
                if let Body::Namespace(namespace) = self.node(node)?.body {
                    return Ok(namespace.text());
                }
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
        let files = [name(b"fd")?, name(b"exe")?, name(b"cwd")?, name(b"root")?, name(b"cmdline")?, name(b"stat")?, name(b"mounts")?, name(b"mountinfo")?, name(b"comm")?, name(b"environ")?, name(b"status")?, name(b"maps")?, name(b"uid_map")?, name(b"gid_map")?, name(b"setgroups")?];
        let all = self.directory(Tree::ROOT)?.entry(&shown).ok_or(absent)?;
        let own = self.directory(all)?.entry(&number).ok_or(absent)?;
        for file in &files {
            self.unname(own, file, rules.reading)?;
        }
        self.drop_namespaces(rules, own)?;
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
