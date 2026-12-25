//! 偽のホストのファイルの中身。名前は中身の番号を指し、ハードリンクは同じ番号を指す名前を足す。どの名前も指さなくなった中身は
//! 捨てる (欄は外から触れないので、名前の無い中身や中身の無い名前は作れない)。

use std::collections::BTreeMap;

use sake::host::HostPath;

/// 中身の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Body(u64);

/// 名前と中身の表。名前は大文字と小文字の違いを除いた道筋。
#[derive(Clone, Debug, Default)]
pub(crate) struct Contents {
    names: BTreeMap<HostPath, Body>,
    bodies: BTreeMap<Body, Vec<u8>>,
    next: u64,
}

impl Contents {
    /// `path` の中身。
    pub(crate) fn get(&self, path: &HostPath) -> Option<&Vec<u8>> {
        self.bodies.get(self.names.get(path)?)
    }

    /// `path` の中身 (同じ中身を指すどの名前からも変わって見える)。
    pub(crate) fn get_mut(&mut self, path: &HostPath) -> Option<&mut Vec<u8>> {
        self.bodies.get_mut(self.names.get(path)?)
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
        self.names.iter().filter_map(|(path, body)| Some((path, self.bodies.get(body)?.as_slice())))
    }

    /// `path` の中身を `bytes` にする。名前が在れば、その中身を置き換える (他の名前からも見える)。
    pub(crate) fn put(&mut self, path: HostPath, bytes: Vec<u8>) {
        if let Some(contents) = self.get_mut(&path) {
            *contents = bytes;
            return;
        }
        let body = Body(self.next);
        self.next = self.next.saturating_add(1);
        self.names.insert(path, body);
        self.bodies.insert(body, bytes);
    }

    /// `existing` の中身を指す名前 `name` を足す。`existing` が無いか `name` が在れば何もせず `false`。
    pub(crate) fn link(&mut self, existing: &HostPath, name: HostPath) -> bool {
        let Some(&body) = self.names.get(existing) else { return false };
        if self.names.contains_key(&name) {
            return false;
        }
        self.names.insert(name, body);
        true
    }

    /// `path` の中身の番号と、それを指す名前の数。
    pub(crate) fn identity(&self, path: &HostPath) -> Option<(u64, usize)> {
        let body = self.names.get(path)?;
        Some((body.0, self.names.values().filter(|other| *other == body).count()))
    }

    /// `left` と `right` が同じ中身を指すか。
    pub(crate) fn same(&self, left: &HostPath, right: &HostPath) -> bool {
        self.names.get(left).is_some_and(|body| self.names.get(right) == Some(body))
    }

    /// `path` の名前を消す。
    pub(crate) fn remove(&mut self, path: &HostPath) {
        if let Some(body) = self.names.remove(path) {
            self.drop_unnamed(body);
        }
    }

    /// 全ての名前を `renamed` で付け替える。
    pub(crate) fn rename(&mut self, renamed: impl Fn(HostPath) -> HostPath) {
        self.names = std::mem::take(&mut self.names).into_iter().map(|(path, body)| (renamed(path), body)).collect();
    }

    fn drop_unnamed(&mut self, body: Body) {
        if !self.names.values().any(|other| *other == body) {
            self.bodies.remove(&body);
        }
    }
}
