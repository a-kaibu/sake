//! 偽のホストのファイルの中身。名前は中身を自分で持つか、中身の番号を指す。番号は見分けを問われるかハードリンクを足されたときに
//! 付き、どの名前も指さなくなった中身は捨てる (欄は外から触れないので、名前の無い中身や中身の無い名前は作れない)。番号の表は
//! 使うまで何も割り当てない。

use std::collections::BTreeMap;

use sake::host::HostPath;

/// 中身の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Body(u64);

/// 名前が持つ中身。
#[derive(Clone, Debug)]
enum Slot {
    /// この名前だけの中身。
    Sole(Vec<u8>),
    /// 番号の付いた中身 (他の名前も指せる)。
    Shared(Body),
}

/// 名前と中身の表。名前は大文字と小文字の違いを除いた道筋。
#[derive(Clone, Debug, Default)]
pub(crate) struct Contents {
    names: BTreeMap<HostPath, Slot>,
    shared: BTreeMap<Body, Vec<u8>>,
    next: u64,
}

impl Contents {
    /// `path` の中身。
    pub(crate) fn get(&self, path: &HostPath) -> Option<&Vec<u8>> {
        match self.names.get(path)? {
            Slot::Sole(bytes) => Some(bytes),
            Slot::Shared(body) => self.shared.get(body),
        }
    }

    /// `path` の中身 (同じ中身を指すどの名前からも変わって見える)。
    pub(crate) fn get_mut(&mut self, path: &HostPath) -> Option<&mut Vec<u8>> {
        match self.names.get_mut(path)? {
            Slot::Sole(bytes) => Some(bytes),
            Slot::Shared(body) => self.shared.get_mut(body),
        }
    }

    pub(crate) fn contains(&self, path: &HostPath) -> bool {
        self.names.contains_key(path)
    }

    /// ファイルの名前の全て (名前の順)。
    pub(crate) fn paths(&self) -> impl Iterator<Item = &HostPath> {
        self.names.keys()
    }

    /// 名前と中身の組 (名前の順)。
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&HostPath, &[u8])> {
        self.names.keys().filter_map(|path| Some((path, self.get(path)?.as_slice())))
    }

    /// `path` の中身を `bytes` にする。名前が在れば、その中身を置き換える (他の名前からも見える)。
    pub(crate) fn put(&mut self, path: HostPath, bytes: Vec<u8>) {
        if let Some(contents) = self.get_mut(&path) {
            *contents = bytes;
            return;
        }
        self.names.insert(path, Slot::Sole(bytes));
    }

    /// `existing` の中身を指す名前 `name` を足す。`existing` が無いか `name` が在れば何もせず `false`。
    pub(crate) fn link(&mut self, existing: &HostPath, name: HostPath) -> bool {
        if self.names.contains_key(&name) {
            return false;
        }
        let Some(body) = self.share(existing) else { return false };
        self.names.insert(name, Slot::Shared(body));
        true
    }

    /// `path` の中身の番号と、それを指す名前の数。
    pub(crate) fn identity(&mut self, path: &HostPath) -> Option<(u64, usize)> {
        let body = self.share(path)?;
        Some((body.0, self.names.values().filter(|slot| matches!(slot, Slot::Shared(other) if *other == body)).count()))
    }

    /// `path` の中身を他の名前も指すか。
    pub(crate) fn named_twice(&self, path: &HostPath) -> bool {
        let Some(Slot::Shared(body)) = self.names.get(path) else { return false };
        self.names.values().filter(|slot| matches!(slot, Slot::Shared(other) if other == body)).count() > 1
    }

    /// `left` と `right` が同じ中身を指すか。
    pub(crate) fn same(&self, left: &HostPath, right: &HostPath) -> bool {
        match (self.names.get(left), self.names.get(right)) {
            (Some(Slot::Shared(left)), Some(Slot::Shared(right))) => left == right,
            (Some(_), Some(_)) => left == right,
            (None, _) | (_, None) => false,
        }
    }

    /// `path` の名前を消す。
    pub(crate) fn remove(&mut self, path: &HostPath) {
        if let Some(Slot::Shared(body)) = self.names.remove(path) {
            self.drop_unnamed(body);
        }
    }

    /// 全ての名前を `renamed` で付け替える。
    pub(crate) fn rename(&mut self, renamed: impl Fn(HostPath) -> HostPath) {
        self.names = std::mem::take(&mut self.names).into_iter().map(|(path, slot)| (renamed(path), slot)).collect();
    }

    /// `path` の中身に番号を付ける (付いていればその番号)。
    fn share(&mut self, path: &HostPath) -> Option<Body> {
        let slot = self.names.get_mut(path)?;
        match slot {
            Slot::Shared(body) => Some(*body),
            Slot::Sole(bytes) => {
                let body = Body(self.next);
                self.next = self.next.saturating_add(1);
                self.shared.insert(body, std::mem::take(bytes));
                *slot = Slot::Shared(body);
                Some(body)
            }
        }
    }

    fn drop_unnamed(&mut self, body: Body) {
        if !self.names.values().any(|slot| matches!(slot, Slot::Shared(other) if *other == body)) {
            self.shared.remove(&body);
        }
    }
}
