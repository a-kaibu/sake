//! `/proc/<番号>/ns` を置く。

use crate::{Answer, Files, Identity};
use crate::namespace::{LINKS, Namespace};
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
}
