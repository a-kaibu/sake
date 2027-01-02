//! `/proc/<番号>/ns` を置く。

use crate::{Answer, Failure, Files, Identity, Process};
use crate::namespace::{LINKS, Namespace, Space};
use crate::store::Store;
use crate::tree::{Magic, NewBody, Origin, RIGHTS};

/// `ns` のディレクトリの権限 (持ち主だけが並べられ、誰でも中の名前をたどれる)。
const LINKS_DIRECTORY: u16 = 0o511;

impl<S: Store> Files<S> {
    /// `path` に、今の利用者の持つ名前空間の並びを置く。どのプロセスも、始めの名前空間に居る。
    pub(super) fn expose_namespaces(&mut self, path: &[u8], (system, owner): (Identity, Identity)) -> Answer<()> {
        let directory = self.tree.plant(&self.rules, path, NewBody::Directory, system, owner, LINKS_DIRECTORY)?;
        self.tree.belong_to_system(directory.node.node, Origin::NamespaceLinks)?;
        // (並びは付けたのが新しい順なので、Linux の順と逆に置く)
        for (name, space) in LINKS.iter().rev() {
            let namespace = Namespace::initial(*space);
            self.tree.found_namespace(namespace, system)?;
            let link = self.tree.plant(&self.rules, &[path, b"/", name].concat(), NewBody::Magic(Magic::Namespace(namespace)), system, owner, RIGHTS)?;
            self.tree.belong_to_system(link.node.node, Origin::Processes)?;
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
        if process == self.tree.process() {
            self.own.overridden = overridden;
        } else {
            self.others.get_mut(&process).ok_or(Failure::Broken("居ないプロセス"))?.0.overridden = overridden;
        }
        self.join_namespace(process, Namespace { space: Space::User, number }, system)
    }

    /// `/proc/<番号>/ns` の `namespace` の種類のリンクの指すものを `namespace` にする。
    ///
    /// # 契約
    /// - 後: 名前空間の節があり、リンクはそれを指す @test(namespaces_look_like_linux)
    pub fn join_namespace(&mut self, process: Process, namespace: Namespace, system: Identity) -> Answer<()> {
        let (link, _) = LINKS.iter().find(|(_, space)| *space == namespace.space).ok_or(Failure::Broken("名前空間の種類が無い"))?;
        self.tree.found_namespace(namespace, system)?;
        self.tree.move_namespace(&self.rules, process, link, Magic::Namespace(namespace))
    }

    /// `/proc/<番号>/ns/time_for_children` の指すものを、番号 `number` の時刻の名前空間 (`None` は始めのもの) にする。
    ///
    /// # 契約
    /// - 後: `ns/time` は変わらない @test(namespaces_look_like_linux)
    pub fn join_time_for_children(&mut self, process: Process, number: Option<u32>, system: Identity) -> Answer<()> {
        let namespace = match number {
            Some(number) => Namespace { space: Space::Time, number },
            None => Namespace::initial(Space::Time),
        };
        self.tree.found_namespace(namespace, system)?;
        self.tree.move_namespace(&self.rules, process, b"time_for_children", Magic::Namespace(namespace))
    }

    /// `/proc/<番号>/ns/pid_for_children` の指すものを `born` にする。`None` は、番号 1 の生まれていない名前空間で、指すものが無い。
    ///
    /// # 契約
    /// - 後: `ns/pid` は変わらない @test(namespaces_look_like_linux)
    pub fn join_pid_for_children(&mut self, process: Process, born: Option<Namespace>, system: Identity) -> Answer<()> {
        let target = match born {
            Some(namespace) => {
                self.tree.found_namespace(namespace, system)?;
                Magic::Namespace(namespace)
            }
            None => Magic::Unborn,
        };
        self.tree.move_namespace(&self.rules, process, b"pid_for_children", target)
    }
}
