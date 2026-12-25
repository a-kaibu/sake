//! 木の中の、動いているプログラムと、プロセスを見せる `/proc` の置き方。

use crate::name::{Part, Step, parts};
use crate::processes::Process;
use crate::program::Program;
use crate::tree::{Magic, NewBody, NodeId, OPEN_DIRECTORY, Tree};
use crate::{Answer, Case, Failure, Identity, Refusal, Rules};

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

    /// カーネルがプロセスを見せるために作ったものにする。
    pub(crate) fn belong_to_system(&mut self, id: NodeId) -> Answer<()> {
        self.node_mut(id)?.system = true;
        Ok(())
    }

    /// カーネルがプロセスを見せるために作ったものでないことを確かめる。
    pub(crate) fn plain(&self, id: NodeId) -> Answer<()> {
        if self.node(id)?.system { Err(Failure::Unmeasured(Case::Processes)) } else { Ok(()) }
    }

    /// 今のプロセス。
    pub(crate) const fn process(&self) -> Process {
        self.process
    }

    /// 今のプロセスを替える。`/proc/self` は `process` を指す。
    pub(crate) const fn enter(&mut self, process: Process) {
        self.process = process;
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
        let program = self.program(process)?;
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
        }
    }

    /// `/proc` からプロセス `process` を除く。
    pub(crate) fn hide(&mut self, rules: &Rules, process: Process) -> Answer<()> {
        let absent = Failure::Broken("/proc に見せていないプロセス");
        let name = |text: &[u8]| match parts(rules, text)?.pop() {
            Some(Step { part: Part::Named(name), .. }) => Ok(name),
            Some(_) | None => Err(absent),
        };
        let (shown, number, program, arguments) = (name(b"proc")?, name(&process.name())?, name(b"exe")?, name(b"cmdline")?);
        let all = self.directory(Tree::ROOT)?.entry(&shown).ok_or(absent)?;
        let own = self.directory(all)?.entry(&number).ok_or(absent)?;
        self.unname(own, &program, rules.reading)?;
        self.unname(own, &arguments, rules.reading)?;
        self.unname(all, &number, rules.reading)?;
        Ok(())
    }
}
