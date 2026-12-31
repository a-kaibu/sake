//! `/proc/<番号>/ns` を置く。

use crate::{Answer, Failure, Files, Identity, Process};
use crate::namespace::{LINKS, Namespace, Space};
use crate::store::Store;
use crate::tree::{Magic, NewBody, Origin, RIGHTS};

/// `ns` のディレクトリの権限 (持ち主だけが並べられ、誰でも中の名前をたどれる)。
const LINKS_DIRECTORY: u16 = 0o511;

impl<S: Store> Files<S> {
    /// `path` に、今の利用者の持つ名前空間の並びを置く。どのプロセスも、始めの名前空間に居る。
    pub(super) fn expose_namespaces(&mut self, path: &[u8], system: Identity) -> Answer<()> {
        let owner = self.own.identity;
        let directory = self.tree.plant(&self.rules, path, NewBody::Directory, system, owner, LINKS_DIRECTORY)?;
        self.tree.belong_to_system(directory.node, Origin::NamespaceLinks)?;
        // (並びは付けたのが新しい順なので、Linux の順と逆に置く)
        for (name, space) in LINKS.iter().rev() {
            let namespace = Namespace::initial(*space);
            self.tree.found_namespace(namespace, system)?;
            let link = self.tree.plant(&self.rules, &[path, b"/", name].concat(), NewBody::Magic(Magic::Namespace(namespace)), system, owner, RIGHTS)?;
            self.tree.belong_to_system(link.node, Origin::Processes)?;
        }
        Ok(())
    }

    /// プロセス `process` を、番号 `number` の利用者の名前空間に入れる。`overridden` は、その名前空間の権限で
    /// 許しを越えられる持ち主。
    ///
    /// # 契約
    /// - 拒む: 居ないプロセスなら内部の食い違い
    /// - 後: `/proc/<番号>/ns/user` は `number` を指し、許しの判断は `overridden` を使う @test(sake-linux::native processes_behave_like_linux)
    pub fn join_user_namespace(&mut self, process: Process, number: u32, overridden: Option<Identity>, system: Identity) -> Answer<()> {
        let own = if process == self.tree.process() {
            &mut self.own
        } else {
            &mut self.others.get_mut(&process).ok_or(Failure::Broken("居ないプロセス"))?.0
        };
        own.overridden = overridden;
        own.user_namespace = Some(number);
        let namespace = Namespace { space: Space::User, number };
        self.tree.found_namespace(namespace, system)?;
        self.tree.move_user_namespace(&self.rules, process, namespace)?;
        Ok(())
    }
}
