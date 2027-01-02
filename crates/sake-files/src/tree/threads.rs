//! スレッドのディレクトリの置き場所と、番号。

use crate::{Answer, Rules, Failure};
use crate::name::{Part, parts, Step};
use crate::processes::Process;
use crate::tree::{Body, Magic, NodeId, Tree};
use sake_num::len64;

impl Tree {
    /// 名前 `text` が、長でないスレッドの番号か。
    pub(crate) fn is_thread_name(&self, text: &[u8]) -> bool {
        let number = std::str::from_utf8(text).ok().and_then(|text| text.parse::<u32>().ok());
        number.is_some_and(|number| self.threads.contains_key(&number) && Process(number).name() == text)
    }

    /// 長でないスレッドの数。
    pub(crate) fn thread_count(&self) -> u64 {
        len64(self.threads.len())
    }

    /// ディレクトリ `alias` の中身を、`real` のものにする。
    pub(crate) fn borrow_entries(&mut self, alias: NodeId, real: NodeId) {
        self.aliases.insert(alias, real);
    }

    /// ディレクトリ `alias` は、もう中身を借りない。
    pub(crate) fn return_entries(&mut self, alias: NodeId) {
        self.aliases.remove(&alias);
    }

    /// `id` を、他の利用者が開けないものにする。
    pub(crate) fn guard(&mut self, id: NodeId) {
        self.guarded.push(id);
    }

    /// 今のスレッドを `thread` にする。`/proc/thread-self` はそのディレクトリを指す。
    pub(crate) const fn enter_thread(&mut self, thread: u32) {
        self.thread = thread;
    }

    /// 長でないスレッド `thread` を覚える。
    pub(crate) fn keep_thread(&mut self, thread: u32, process: Process) {
        self.threads.insert(thread, process);
    }

    /// スレッド `thread` を忘れて、その属していたプロセスを返す。無ければ `None`。
    pub(crate) fn forget_thread(&mut self, thread: u32) -> Option<Process> {
        self.threads.remove(&thread)
    }

    /// `process` の長でないスレッドの番号。
    pub(crate) fn holder_of(&self, thread: u32) -> Option<Process> {
        self.threads.get(&thread).copied()
    }

    /// プロセス `process` の長でないスレッド。
    pub(crate) fn threads_of(&self, process: Process) -> Vec<u32> {
        let mut threads = Vec::new();
        for (thread, holder) in &self.threads {
            if *holder == process {
                threads.push(*thread);
            }
        }
        threads
    }

    /// 根からの名前 `path` のものの番号。途中のリンクはたどらない。無ければ `None`。
    pub(crate) fn planted(&self, rules: &Rules, path: &[u8]) -> Answer<Option<NodeId>> {
        let (top, path) = self.entrance(path);
        let mut rest = if path.is_empty() { Vec::new() } else { parts(rules, path)? };
        let mut at = top.node;
        while let Some(Step { part, .. }) = rest.pop() {
            let name = match part {
                Part::Named(name) => name,
                Part::Here => continue,
                Part::Up | Part::Long | Part::Unusable => return Err(Failure::Broken("木の中の名前でない")),
            };
            let Some(next) = self.directory(at)?.entry(&name) else { return Ok(None) };
            at = next;
        }
        Ok(Some(at))
    }

    /// 名前 `path` のリンクの指すものを `magic` にする。
    pub(crate) fn set_magic(&mut self, rules: &Rules, path: &[u8], magic: Magic) -> Answer<()> {
        let node = self.planted(rules, path)?.ok_or(Failure::Broken("指すものを変える名前が無い"))?;
        self.node_mut(node)?.body = Body::Magic(magic);
        Ok(())
    }

    /// `to` の中身を `from` のものにする。
    pub(crate) fn copy_body(&mut self, rules: &Rules, from: &[u8], to: &[u8]) -> Answer<()> {
        let missing = Failure::Broken("写す名前が無い");
        let from = self.planted(rules, from)?.ok_or(missing)?;
        let to = self.planted(rules, to)?.ok_or(missing)?;
        let body = self.node(from)?.body.clone();
        self.node_mut(to)?.body = body;
        Ok(())
    }
}
