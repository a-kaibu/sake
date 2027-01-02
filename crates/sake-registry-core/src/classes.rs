//! HKEY_CLASSES_ROOT: HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE の Software\Classes を重ねたキー。動きは Windows 実機の記録
//! (guest/regclasses.golden)。
//!
//! 重ねたキーのハンドルは、Classes からの名前の並びと、開いたときに元にした側のキー (利用者の側にあれば利用者の側) を覚える。
//! 使うたびに両方の側を名前からたどり直すので、後からできた利用者の側のキーも見える。元にしたキーが消されたハンドルは使えない。

#[cfg(test)]
mod tests;

use std::borrow::Cow;

use sake_kernel32_core::handles::key::KeyId;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::step::Halt;

use crate::create::{Path, create_path};
use crate::keys::{Keys, lost};
use crate::names::{Spelling, child, walk};
use crate::tree::{Lasting, Node, Registry, Root, Value, folded};

/// 重ねたキーの一つ。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(crate) struct Entry {
    /// Classes からの名前の並び (大文字にした名前)。
    path: Vec<Vec<u16>>,
    /// 元にした側のキー。
    primary: KeyId,
}

/// 開いた重ねたキー。
#[derive(Debug, Default, Save)]
pub(crate) struct Opened {
    by_id: BTreeMap<KeyId, Entry>,
    by_entry: BTreeMap<Entry, KeyId>,
}

/// 重ねたキーの、今の両方の側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sides {
    /// 重ねたキーの番号 (ハンドルが覚える)。
    pub id: KeyId,
    /// 利用者の側のキー。
    pub user: Option<KeyId>,
    /// マシンの側のキー。
    pub machine: Option<KeyId>,
}

/// ハンドルの指すキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// 一つのキー。
    Key(KeyId),
    /// HKEY_CLASSES_ROOT の下の重ねたキー。
    Classes(Sides),
}

impl Target {
    /// ハンドルが覚える番号。
    pub(crate) const fn id(self) -> KeyId {
        match self {
            Target::Key(id) | Target::Classes(Sides { id, .. }) => id,
        }
    }
}

impl Registry {
    /// 名前の並び `path` と元の側 `primary` の重ねたキーの番号。無ければ足す。
    fn merged_id(&mut self, path: Vec<Vec<u16>>, primary: KeyId) -> KeyId {
        let entry = Entry { path, primary };
        if let Some(id) = self.merged.by_entry.get(&entry) {
            return *id;
        }
        let id = self.fresh();
        self.merged.by_id.insert(id, entry.clone());
        self.merged.by_entry.insert(entry, id);
        id
    }

    /// 番号の重ねたキー。
    pub(crate) fn merged_entry(&self, id: KeyId) -> Option<&Entry> {
        self.merged.by_id.get(&id)
    }
}

impl Keys<'_> {
    /// `side` の Software\Classes のキー。
    fn classes_root(&mut self, side: Root) -> KeyId {
        let root = self.root(side);
        self.registry.path(root, &["Software", "Classes"])
    }

    /// マシンの側の根 (64 ビットのプログラムは 64 ビットの見え方)。
    const fn machine_side(&self) -> Root {
        if self.word.is_wide() { Root::Machine64 } else { Root::Machine }
    }

    /// Classes からの名前の並び `path` の、両方の側のキー。
    ///
    /// # Errors
    ///
    /// 在るか分からない子を通る名前 ([`child`])。
    fn both(&mut self, path: &[Vec<u16>]) -> Result<[Option<KeyId>; 2], Halt> {
        let mut found = [None, None];
        for (slot, side) in found.iter_mut().zip([Root::User, self.machine_side()]) {
            let mut at = Some(self.classes_root(side));
            for part in path {
                at = match at {
                    Some(parent) => child(self.registry, parent, part)?,
                    None => None,
                };
            }
            *slot = at;
        }
        Ok(found)
    }

    /// ハンドルの覚える番号 `id` の指すもの。重ねたキーの元にした側が消されていれば `None`。
    ///
    /// # Errors
    ///
    /// 在るか分からない子を通る名前。
    pub(crate) fn target(&mut self, id: KeyId) -> Result<Option<Target>, Halt> {
        let Some(Entry { path, primary }) = self.registry.merged_entry(id).cloned() else {
            return Ok(self.registry.node(id).map(|_| Target::Key(id)));
        };
        if self.registry.node(primary).is_none() {
            return Ok(None);
        }
        let [user, machine] = self.both(&path)?;
        Ok(Some(Target::Classes(Sides { id, user, machine })))
    }

    /// HKEY_CLASSES_ROOT そのもの。
    ///
    /// # Errors
    ///
    /// 在るか分からない子を通る名前。
    pub(crate) fn classes(&mut self) -> Result<Target, Halt> {
        let primary = self.classes_root(Root::User);
        let [user, machine] = self.both(&[])?;
        let id = self.registry.merged_id(Vec::new(), primary);
        Ok(Target::Classes(Sides { id, user, machine }))
    }

    /// `from` の下の名前 `name` の先。どちらの側にも無ければ `None`。
    ///
    /// # Errors
    ///
    /// [`walk`] の拒む名前。
    pub(crate) fn walk(&mut self, from: Target, name: &[u16], spelling: Spelling) -> Result<Option<Target>, Halt> {
        let sides = match from {
            Target::Key(id) => return Ok(walk(self.registry, id, name, spelling)?.map(Target::Key)),
            Target::Classes(sides) => sides,
        };
        let mut path = self.registry.merged_entry(sides.id).ok_or(lost())?.path.clone();
        if name.is_empty() {
            return Ok(Some(from));
        }
        path.extend(crate::names::parts(name, spelling)?.into_iter().map(folded));
        let [user, machine] = self.both(&path)?;
        Ok(user.or(machine).map(|primary| Target::Classes(Sides { id: self.registry.merged_id(path, primary), user, machine })))
    }

    /// `from` の下の名前 `name` の先を、無ければ作る。重ねたキーは、どちらかの側にあればそれを開き、無ければマシンの側に作る
    /// (guest/regclasses.golden の create.*・uo.made)。
    ///
    /// # Errors
    ///
    /// [`create_path`] の拒む名前。
    pub(crate) fn create(&mut self, from: Target, name: &[u16], class_of: (u64, Lasting, &crate::class::Class)) -> Result<Made, Halt> {
        let sides = match from {
            Target::Key(id) => return Ok(Made::of(create_path(self.registry, id, name, class_of)?)),
            Target::Classes(sides) => sides,
        };
        if let Some(found) = self.walk(from, name, Spelling::Strict)? {
            return Ok(Made::Reached(found, false));
        }
        let mut whole: Vec<u16> = Vec::new();
        let path = self.registry.merged_entry(sides.id).ok_or(lost())?.path.clone();
        for part in path.iter().map(Vec::as_slice).chain([name]) {
            if !whole.is_empty() {
                whole.push(crate::names::BACKSLASH);
            }
            whole.extend_from_slice(part);
        }
        let machine = self.classes_root(self.machine_side());
        if let refused @ Path::ChildMustBeVolatile { .. } = create_path(self.registry, machine, &whole, class_of)? {
            return Ok(Made::of(refused));
        }
        let top = self.classes()?;
        let found = self.walk(top, &whole, Spelling::Strict)?.ok_or(lost())?;
        Ok(Made::Reached(found, true))
    }

    /// 読むキー。重ねたキーは、両方の側を重ねた形。
    pub(crate) fn view(&self, target: Target) -> Result<Cow<'_, Node>, Halt> {
        Ok(match target {
            Target::Key(id) => Cow::Borrowed(self.node(id)?),
            Target::Classes(Sides { user: Some(user), machine: Some(machine), .. }) => Cow::Owned(self.node(user)?.overlaid(self.node(machine)?)),
            Target::Classes(Sides { user, machine, .. }) => Cow::Borrowed(self.node(user.or(machine).ok_or(lost())?)?),
        })
    }

    /// 値を読むときに順にたどるキー (先のキーに無ければ次)。
    pub(crate) const fn layers(target: Target) -> [Option<KeyId>; 2] {
        match target {
            Target::Key(id) => [Some(id), None],
            Target::Classes(Sides { user, machine, .. }) => [user, machine],
        }
    }

    /// 値を書くキー。重ねたキーは利用者の側、無ければマシンの側 (guest/regclasses.golden の set.*・later.*)。
    pub(crate) fn written_key(target: Target) -> Result<KeyId, Halt> {
        Self::layers(target).into_iter().flatten().next().ok_or(lost())
    }

    /// 値 `name` を持つキー。どれにも無ければ、値を書くキー。
    pub(crate) fn holding(&self, target: Target, name: &[u16]) -> Result<KeyId, Halt> {
        for id in Self::layers(target).into_iter().flatten() {
            if self.node(id)?.named(name).is_some() {
                return Ok(id);
            }
        }
        Self::written_key(target)
    }

    /// 値 `name`。無いと分かっていれば `None`。
    ///
    /// # Errors
    ///
    /// 在るか測っていない値。
    pub(crate) fn value(&self, target: Target, name: &[u16]) -> Result<Option<&Value>, Halt> {
        for id in Self::layers(target).into_iter().flatten() {
            if let Some(value) = crate::values::found(self.node(id)?, name)? {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }
}

/// [`Keys::create`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Made {
    /// 先のキーと、作ったか。
    Reached(Target, bool),
    /// 揮発のキーの下に、残るキーは作れない。名前の途中まで在ったか。
    ChildMustBeVolatile { traversed: bool },
}

impl Made {
    /// 一つのキーの下で作った答え。
    const fn of(path: Path) -> Self {
        match path {
            Path::Reached(id, created) => Made::Reached(Target::Key(id), created),
            Path::ChildMustBeVolatile { traversed } => Made::ChildMustBeVolatile { traversed },
        }
    }
}
