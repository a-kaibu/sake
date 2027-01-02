//! `/proc/<番号>/mem` を指す記述子。開いたときのアドレス空間を持ち、プロセスが `execve` するか終わると、読んでも何も無くなる。

use crate::store::Store;
use crate::table::Target;
use crate::tree::{Body, NewBody, Told};
use crate::{Access, Answer, Failure, Files, Identity, Process};

use super::MEMORY_RIGHTS;

/// `/proc/<番号>/mem` を指す記述子の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressSpace {
    /// 番号。
    pub process: Process,
    /// 開いた後に、空間が入れ替わったか、プロセスが終わっていないか。
    pub current: bool,
    /// 今の位置 (番地)。
    pub offset: i64,
    /// 開いた向き。
    pub access: Access,
}

impl<S: Store> Files<S> {
    /// 記述子 `fd` が `/proc/<番号>/mem` なら、その様子。
    ///
    /// # 契約
    /// - 後: 他の記述子 (開いていないものも) は `None` @test(proc_memory_behaves_like_linux)
    #[must_use]
    pub fn address_space(&self, fd: i32) -> Option<AddressSpace> {
        let description = self.table.description(fd).ok()?;
        let Target::Node(id) = description.target else { return None };
        let Body::Told(Told::AddressSpace(process)) = self.tree.node(id).ok()?.body else { return None };
        Some(AddressSpace { process, current: self.tree.is_named(id), offset: description.offset, access: description.opened.access })
    }

    /// `execve` したプロセス `process` の `mem` を新しい節にする。前から開いている記述子は、何も読まなくなる。
    ///
    /// # 契約
    /// - 拒む: 見せていないプロセスは `Failure::Broken`
    /// - 後: 前の記述子の [`Files::address_space`] は今でない @test(proc_memory_behaves_like_linux)
    pub fn renew_address_space(&mut self, process: Process, system: Identity) -> Answer<()> {
        let absent = Failure::Broken("/proc に mem の無いプロセス");
        let own = [b"/proc/", process.name().as_slice()].concat();
        let task = [&own, b"/task/".as_slice(), process.name().as_slice()].concat();
        for directory in [own, task] {
            let parent = self.tree.planted(&self.rules, &directory)?.ok_or(absent)?;
            let entry = super::reveal::named(&self.rules, b"mem")?;
            let id = self.tree.entry_of(parent, &entry)?.ok_or(absent)?;
            let owner = self.tree.node(id)?.owner;
            self.tree.unname(parent, &entry, self.rules.reading)?;
            self.expose(&[directory, b"/mem".to_vec()].concat(), NewBody::Told(Told::AddressSpace(process)), (owner, MEMORY_RIGHTS), system)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
