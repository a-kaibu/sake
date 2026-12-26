//! 名前の付いたテクスチャ (kikizake の opengl の tex-open-0 と guest/gltexname.golden、Windows 実機)。
//!
//! 名前とテクスチャは別のもの: 名前を消しても、今のテクスチャにしている文脈がある間は、テクスチャは残る。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::error::GlError;
use crate::texture::Target;
use crate::texture::object::Object;

/// テクスチャの番号。名前と違い、使い直さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Key(#[save(1)] u64);

/// 置いてあるテクスチャ。
#[derive(Clone, Debug, PartialEq, Save)]
struct Kept {
    /// 中身。
    #[save(1)]
    object: Object,
    /// 今のテクスチャにしている文脈の数。
    #[save(2)]
    users: u32,
    /// 名前があるか。
    #[save(3)]
    named: bool,
}

/// 名前の付いたテクスチャ。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct Library {
    /// 使っている名前。glGenTextures が渡して、まだ使われていない名前は `None`。
    #[save(1)]
    names: BTreeMap<u32, Option<Key>>,
    /// 置いてあるテクスチャ。
    #[save(2)]
    objects: BTreeMap<Key, Kept>,
    /// 次の番号。
    #[save(3)]
    next: u64,
}

/// 使っている名前 `used` (小さい順) の間の、`count` 個続く空きの初めの名前。
///
/// # 契約
/// - 後: 1 から数えて最も小さい、`count` 個の名前が全て空いている所 @test(sake-gl texture::tests::names_come_in_one_run) @kani(gl_texture_run)
pub(crate) fn run<I: Iterator<Item = u32>>(used: I, count: u32) -> u32 {
    let mut first = 1u32;
    for name in used {
        if name.saturating_sub(first) >= count {
            break;
        }
        first = name.saturating_add(1);
    }
    first
}

impl Library {
    /// 番号 `key` のテクスチャ。
    ///
    /// # 契約
    /// - 拒む: 片付けたテクスチャは `None`
    /// - 後: その番号のテクスチャ @test(sake-gl texture::tests::names_are_bound_to_one_target)
    #[must_use]
    pub fn get(&self, key: Key) -> Option<&Object> {
        self.objects.get(&key).map(|kept| &kept.object)
    }

    /// 番号 `key` のテクスチャを変えるもの。
    ///
    /// # 契約
    /// - 拒む: 片付けたテクスチャは `None`
    /// - 後: その番号のテクスチャ @test(sake-gl texture::tests::names_are_bound_to_one_target)
    pub fn get_mut(&mut self, key: Key) -> Option<&mut Object> {
        self.objects.get_mut(&key).map(|kept| &mut kept.object)
    }

    /// 名前 `name` のテクスチャの番号。
    ///
    /// # 契約
    /// - 拒む: 一度も使っていない名前と 0 は `None`
    /// - 後: その名前のもの @test(sake-gl texture::tests::names_are_bound_to_one_target)
    #[must_use]
    pub fn find(&self, name: u32) -> Option<Key> {
        *self.names.get(&name)?
    }

    /// 名前が一つも無いか。
    ///
    /// # 契約
    /// - 後: 渡しただけの名前も数える @test(sake-gl texture::tests::names_come_in_one_run)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// 名前 `name` のテクスチャを、一つの文脈の今のものにする。無ければ種類 `target` のものを作る。
    ///
    /// # 契約
    /// - 拒む: 別の種類のものがあれば [`GlError::InvalidOperation`]
    /// - 後: 名前は種類 `target` のテクスチャを持つ @test(sake-gl texture::tests::names_are_bound_to_one_target)
    /// - 失敗: 何も変えない @test(sake-gl texture::tests::names_are_bound_to_one_target)
    #[flux_rs::spec(fn(&mut Self, u32, Target) -> Result<Key, GlError>)]
    pub(crate) fn take(&mut self, name: u32, target: Target) -> Result<Key, GlError> {
        let found = self.find(name);
        if found.and_then(|key| self.get(key)).is_some_and(|object| object.target != target) {
            return Err(GlError::InvalidOperation);
        }
        let key = found.absent_with(Absent::NotFound, || self.make(name, target));
        if let Some(kept) = self.objects.get_mut(&key) {
            kept.users = kept.users.saturating_add(1);
        }
        Ok(key)
    }

    /// 名前 `name` の、種類 `target` の新しいテクスチャを作る。
    ///
    /// # 契約
    /// - 後: 番号はどのテクスチャとも違い、使う文脈はまだ無い @test(sake-gl texture::tests::names_are_bound_to_one_target)
    #[flux_rs::spec(fn(&mut Self, u32, Target) -> Key)]
    fn make(&mut self, name: u32, target: Target) -> Key {
        let key = Key(self.next);
        self.next = self.next.saturating_add(1);
        self.objects.insert(key, Kept { object: Object::new(target), users: 0, named: true });
        self.names.insert(name, Some(key));
        key
    }

    /// 一つの文脈が、番号 `key` のテクスチャを今のものでなくする。
    ///
    /// # 契約
    /// - 後: 名前も、使う文脈も無くなれば片付ける @test(sake-gl texture::tests::deleted_textures_stay_while_they_are_bound)
    pub(crate) fn leave(&mut self, key: Key) {
        if let Some(kept) = self.objects.get_mut(&key) {
            kept.users = kept.users.saturating_sub(1);
        }
        self.sweep(key);
    }

    /// 番号 `key` のテクスチャを、要らなければ片付ける。
    ///
    /// # 契約
    /// - 後: 名前か使う文脈があれば残る @test(sake-gl texture::tests::deleted_textures_stay_while_they_are_bound)
    fn sweep(&mut self, key: Key) {
        if self.objects.get(&key).is_some_and(|kept| !kept.named && kept.users == 0) {
            self.objects.remove(&key);
        }
    }

    /// 名前 `name` を消す。
    ///
    /// # 契約
    /// - 後: 使っていた名前なら真で、名前は空きに戻る @test(sake-gl texture::tests::deleted_names_are_free_again)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub(crate) fn remove(&mut self, name: u32) -> bool {
        let Some(key) = self.names.remove(&name) else { return false };
        if let Some(key) = key {
            if let Some(kept) = self.objects.get_mut(&key) {
                kept.named = false;
            }
            self.sweep(key);
        }
        true
    }

    /// `count` 個の続いた空きの、初めの名前 (glGenTextures)。
    ///
    /// # 契約
    /// - 後: [`run`] の答え @test(sake-gl texture::tests::names_come_in_one_run)
    #[must_use]
    pub fn free(&self, count: u32) -> u32 {
        run(self.names.keys().copied(), count)
    }

    /// 空いている名前 `names` を渡したことにする。
    ///
    /// # 契約
    /// - 後: 次の [`Library::free`] は渡した名前を避ける @test(sake-gl texture::tests::names_come_in_one_run)
    #[flux_rs::spec(fn(&mut Self, core::ops::Range<u32>))]
    pub fn hand_out(&mut self, names: core::ops::Range<u32>) {
        for name in names {
            self.names.entry(name).or_default();
        }
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;

    use super::Library;

    proptest! {
        /// 渡した名前は使っている名前になるが、テクスチャはまだ無い。
        #[test]
        fn handed_out_names_have_no_texture(first in 1u32..1000, count in 0u32..32, asked in 1u32..1100) {
            let mut library = Library::default();
            let range = first..first.saturating_add(count);
            library.hand_out(range.clone());
            prop_assert_eq!(library.names.contains_key(&asked), range.contains(&asked));
            prop_assert_eq!(library.find(asked), None);
        }
    }
}
