//! 名前空間の節と、プロセスのディレクトリの中の名前空間の並び。

use sake_ordered::BTreeMap;

use crate::{Answer, Failure, Identity, Refusal, Rules};
use crate::name::{Part, parts, Step};
use crate::namespace::{LINKS, Namespace, Space};
use crate::processes::Process;
use crate::times::Times;

use super::{Body, Magic, Node, NodeId, Origin, Tree};

/// nsfs の節の権限 (誰でも読める)。
const NAMESPACE_RIGHTS: u16 = 0o444;

impl Tree {
    /// `namespace` の節が無ければ作る。持ち主は `system`。
    pub(crate) fn found_namespace(&mut self, namespace: Namespace, system: Identity) -> Answer<()> {
        if self.namespaces.contains_key(&namespace) {
            return Ok(());
        }
        let id = NodeId(self.next);
        self.next = self.next.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        let node = Node { body: Body::Namespace(namespace), mode: NAMESPACE_RIGHTS, owner: system, names: 0, times: Times::new(self.now), holds: 1, adoptable: false, origin: Origin::Namespaces, unnoted: false, attributes: BTreeMap::new() };
        self.nodes.insert(id, node);
        self.namespaces.insert(namespace, id);
        Ok(())
    }

    /// `namespace` の節。
    pub(crate) fn namespace_node(&self, namespace: Namespace) -> Answer<NodeId> {
        self.namespaces.get(&namespace).copied().ok_or(Failure::Broken("名前空間の節が無い"))
    }

    /// 節の他に使うもの (開いた記述子) のある `space` の名前空間の番号。
    pub(crate) fn opened_namespaces(&self, space: Space) -> Vec<u32> {
        let mut numbers = Vec::new();
        for (namespace, id) in &self.namespaces {
            let Some(node) = self.nodes.get(id) else { continue };
            if namespace.space == space && node.holds > 1 {
                numbers.push(namespace.number);
            }
        }
        numbers
    }

    /// 木の使い続けている名前空間の節。
    pub(crate) fn namespace_nodes(&self) -> impl Iterator<Item = NodeId> {
        self.namespaces.values().copied()
    }

    /// `/proc/<番号>/ns` と、そのスレッドの `ns` の、`namespace` の種類のリンクの指すものを `namespace` にする。
    /// `/proc` に見せていないプロセスは何もしない。
    pub(crate) fn move_namespace(&mut self, rules: &Rules, process: Process, namespace: Namespace) -> Answer<()> {
        let number = process.name();
        let (link, _) = LINKS.iter().find(|(_, space)| *space == namespace.space).ok_or(Failure::Broken("名前空間の種類が無い"))?;
        let base = [b"/proc/".as_slice(), &number].concat();
        let mut directories = vec![base.clone()];
        directories.push([base.as_slice(), b"/task/", &number].concat());
        for thread in self.threads_of(process) {
            let name = Process(thread).name();
            directories.push([b"/proc/".as_slice(), &name].concat());
            directories.push([base.as_slice(), b"/task/", &name].concat());
        }
        for directory in directories {
            let Some(at) = self.planted(rules, &[directory.as_slice(), b"/ns/", link].concat())? else { continue };
            self.node_mut(at)?.body = Body::Magic(Magic::Namespace(namespace));
        }
        Ok(())
    }

    /// プロセスのディレクトリ `process` から、`ns` とその中の名前を外す。
    pub(crate) fn drop_namespaces(&mut self, rules: &Rules, process: NodeId) -> Answer<()> {
        let name = |text: &[u8]| match parts(rules, text)?.pop() {
            Some(Step { part: Part::Named(name), .. }) => Ok(name),
            Some(_) | None => Err(Failure::from(Refusal::Invalid)),
        };
        let directory = name(b"ns")?;
        let listed = self.directory(process)?.entry(&directory).ok_or(Failure::Broken("名前空間のディレクトリが無い"))?;
        for (link, _) in LINKS {
            self.unname(listed, &name(link)?, rules.reading)?;
        }
        self.unname(process, &directory, rules.reading)?;
        Ok(())
    }
}
