//! 名前・意味の名前・番号から引数を探し、ハンドルの番号を付ける。
//!
//! ハンドルの番号は引数 (注釈と欄を含む)、テクニック、パスの順に通しで振る。

use sake_num::{Absent, OrAbsent as _};

use super::{Parameter, Table};

/// ハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// 引数。
    Parameter(u32),
    /// テクニック。
    Technique(u32),
    /// パス。
    Pass(PassAt),
}

/// テクニックの中のパスの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassAt {
    /// テクニック。
    pub technique: u32,
    /// その中の番号。
    pub pass: u32,
}

/// 親の中の子の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child {
    /// 親の引数。
    pub of: u32,
    /// その中の番号。
    pub at: u32,
}

/// 名前の一覧から `name` を探す。大文字と小文字は区別する (guest/d3dxfx.golden)。
fn exact<'a>(name: &[u8], mut names: impl Iterator<Item = &'a [u8]>) -> Option<u32> {
    names.position(|one| one == name).and_then(sake_num::len32)
}

/// `a[2]` を `a` と 2 に分ける。
fn subscript(part: &[u8]) -> Option<(&[u8], Option<u32>)> {
    let Some(open) = part.iter().position(|byte| *byte == b'[') else { return Some((part, None)) };
    let (name, rest) = part.split_at_checked(open)?;
    let digits = rest.strip_prefix(b"[")?.strip_suffix(b"]")?;
    let index = core::str::from_utf8(digits).ok()?.parse().ok()?;
    Some((name, Some(index)))
}

/// 名前をたどる範囲: 引数の並びと、一番上の引数の番号。
#[derive(Clone, Copy)]
pub(super) struct Scope<'a> {
    pub(super) parameters: &'a [Parameter],
    pub(super) top: &'a [u32],
}

impl<'a> Scope<'a> {
    fn parameter(self, index: u32) -> Option<&'a Parameter> {
        self.parameters.get(sake_num::host_len(index))
    }

    fn named_in(self, scope: &[u32], name: &[u8], semantic: bool) -> Option<u32> {
        let texts = scope.iter().map(|index| {
            self.parameter(*index).map(|found| if semantic { &found.semantic[..] } else { &found.name[..] }).absent(Absent::NotFound, &[])
        });
        exact(name, texts).and_then(|at| scope.get(sake_num::host_len(at)).copied())
    }

    fn fields(self, index: u32) -> &'a [u32] {
        self.parameter(index).filter(|found| found.elements == 0).map(|found| &found.children[..]).absent(Absent::NotFound, &[])
    }

    fn element(self, Child { of, at }: Child) -> Option<u32> {
        let found = self.parameter(of).filter(|found| found.elements != 0)?;
        found.children.get(sake_num::host_len(at)).copied()
    }

    /// `parent` (一番上なら `None`) の下の `path` (`a.b[1]`) の引数。
    pub(super) fn path(self, parent: Option<u32>, path: &[u8]) -> Option<u32> {
        let mut found = parent;
        for part in path.split(|byte| *byte == b'.') {
            let scope = match found {
                Some(at) => self.fields(at),
                None => self.top,
            };
            let (name, index) = subscript(part)?;
            let mut next = self.named_in(scope, name, false)?;
            if let Some(index) = index {
                next = self.element(Child { of: next, at: index })?;
            }
            found = Some(next);
        }
        found
    }
}

impl Table {
    fn parameter(&self, index: u32) -> Option<&Parameter> {
        self.parameters.get(sake_num::host_len(index))
    }

    /// 通しの番号の数。
    ///
    /// @test(effect::tests::numbers_come_back)
    #[must_use]
    pub fn items(&self) -> Option<u32> {
        let mut count = sake_num::len32(self.parameters.len())?.checked_add(sake_num::len32(self.techniques.len())?)?;
        for technique in &self.techniques {
            count = count.checked_add(sake_num::len32(technique.passes.len())?)?;
        }
        Some(count)
    }

    /// `item` の通しの番号。
    ///
    /// @test(effect::tests::numbers_come_back)
    #[must_use]
    pub fn number(&self, item: Item) -> Option<u32> {
        let parameters = sake_num::len32(self.parameters.len())?;
        match item {
            Item::Parameter(index) => (index < parameters).then_some(index),
            Item::Technique(index) => parameters.checked_add(index),
            Item::Pass(PassAt { technique, pass }) => {
                let mut before = parameters.checked_add(sake_num::len32(self.techniques.len())?)?;
                for earlier in self.techniques.get(..sake_num::host_len(technique))? {
                    before = before.checked_add(sake_num::len32(earlier.passes.len())?)?;
                }
                before.checked_add(pass)
            }
        }
    }

    /// 通しの番号が指すもの。
    ///
    /// @test(effect::tests::numbers_come_back)
    #[must_use]
    pub fn item(&self, number: u32) -> Option<Item> {
        let parameters = sake_num::len32(self.parameters.len())?;
        let Some(rest) = number.checked_sub(parameters) else { return Some(Item::Parameter(number)) };
        let techniques = sake_num::len32(self.techniques.len())?;
        let Some(mut rest) = rest.checked_sub(techniques) else { return Some(Item::Technique(rest)) };
        for (technique, one) in self.techniques.iter().enumerate() {
            let passes = sake_num::len32(one.passes.len())?;
            match rest.checked_sub(passes) {
                Some(after) => rest = after,
                None => return Some(Item::Pass(PassAt { technique: sake_num::len32(technique)?, pass: rest })),
            }
        }
        None
    }

    /// `scope` の引数のうち、名前 (`semantic` なら意味の名前) が `name` のもの。
    fn named_in(&self, scope: &[u32], name: &[u8], semantic: bool) -> Option<u32> {
        Scope { parameters: &self.parameters, top: &self.top }.named_in(scope, name, semantic)
    }

    /// 欄を持つ構造体の欄 (配列でない)。
    fn fields(&self, index: u32) -> &[u32] {
        Scope { parameters: &self.parameters, top: &self.top }.fields(index)
    }

    /// `parent` (一番上なら `None`) の下の `path` (`a.b[1]@c`) の引数。
    ///
    /// @test(effect::tests::lookups_agree_with_the_table)
    #[must_use]
    pub fn by_name(&self, parent: Option<u32>, path: &[u8]) -> Option<u32> {
        let mut parts = path.splitn(2, |byte| *byte == b'@');
        let main = parts.next().absent(Absent::PastEnd, &[]);
        let annotation = parts.next();
        let mut found = parent;
        if !main.is_empty() || annotation.is_none() {
            found = Some(Scope { parameters: &self.parameters, top: &self.top }.path(parent, main)?);
        }
        let Some(annotation) = annotation else { return found };
        self.annotation_by_name(Item::Parameter(found?), annotation)
    }

    /// `parent` の下で意味の名前が `semantic` の引数。
    ///
    /// @test(effect::tests::lookups_agree_with_the_table)
    #[must_use]
    pub fn by_semantic(&self, parent: Option<u32>, semantic: &[u8]) -> Option<u32> {
        let scope = match parent {
            Some(at) => self.fields(at),
            None => &self.top[..],
        };
        if semantic.is_empty() {
            return None;
        }
        self.named_in(scope, semantic, true)
    }

    /// 配列の引数か。
    ///
    /// @test(effect::tests::lookups_agree_with_the_table)
    #[must_use]
    pub fn is_array(&self, index: u32) -> bool {
        self.parameter(index).is_some_and(|found| found.elements != 0)
    }

    /// 配列の要素。配列でなければ `None`。
    ///
    /// @test(effect::tests::paths_reach_fields_and_annotations)
    #[must_use]
    pub fn element(&self, child: Child) -> Option<u32> {
        Scope { parameters: &self.parameters, top: &self.top }.element(child)
    }

    /// 構造体の欄。配列には欄が無い (配列への問い合わせは呼ぶ側が測っていないとして止める)。
    ///
    /// @test(effect::tests::paths_reach_fields_and_annotations)
    #[must_use]
    pub fn member(&self, Child { of, at }: Child) -> Option<u32> {
        self.fields(of).get(sake_num::host_len(at)).copied()
    }

    /// 注釈の並び。
    fn annotations(&self, of: Item) -> &[u32] {
        match of {
            Item::Parameter(index) => self.parameter(index).map(|found| &found.annotations[..]).absent(Absent::NotFound, &[]),
            Item::Technique(index) => self.techniques.get(sake_num::host_len(index)).map(|found| &found.annotations[..]).absent(Absent::NotFound, &[]),
            Item::Pass(PassAt { technique, pass }) => {
                let found = self.techniques.get(sake_num::host_len(technique)).and_then(|one| one.passes.get(sake_num::host_len(pass)));
                found.map(|found| &found.annotations[..]).absent(Absent::NotFound, &[])
            }
        }
    }

    /// `of` の `index` 番目の注釈。
    ///
    /// @test(effect::tests::paths_reach_fields_and_annotations)
    #[must_use]
    pub fn annotation(&self, of: Item, index: u32) -> Option<u32> {
        self.annotations(of).get(sake_num::host_len(index)).copied()
    }

    /// `of` の名前が `name` の注釈。
    ///
    /// @test(effect::tests::paths_reach_fields_and_annotations)
    #[must_use]
    pub fn annotation_by_name(&self, of: Item, name: &[u8]) -> Option<u32> {
        self.named_in(self.annotations(of), name, false)
    }

    /// 名前が `name` のテクニック。
    ///
    /// @test(effect::tests::lookups_agree_with_the_table)
    #[must_use]
    pub fn technique_by_name(&self, name: &[u8]) -> Option<u32> {
        exact(name, self.techniques.iter().map(|one| &one.name[..]))
    }

    /// テクニックの中の名前が `name` のパス。
    ///
    /// @test(effect::tests::lookups_agree_with_the_table)
    #[must_use]
    pub fn pass_by_name(&self, technique: u32, name: &[u8]) -> Option<u32> {
        let found = self.techniques.get(sake_num::host_len(technique))?;
        exact(name, found.passes.iter().map(|one| &one.name[..]))
    }
}
