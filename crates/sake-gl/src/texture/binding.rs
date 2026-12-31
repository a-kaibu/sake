//! テクスチャの名前を束ねる・消す・戻す。

use sake_num::{Absent, OrAbsent};
use super::{Held, Pair, Target, Textures};
use crate::error::GlError;
use crate::shared::Shared;

impl Textures {
    /// 名前 `name` を種類 `target` の今のテクスチャにする (glBindTexture)。
    ///
    /// # 契約
    /// - 拒む: 別の種類の名前は [`GlError::InvalidOperation`]
    /// - 後: 知らない名前には新しいテクスチャを作る。値はテクスチャのもの @test(sake-gl texture::tests::names_are_bound_to_one_target)
    /// - 失敗: 何も変えない @test(sake-gl texture::tests::names_are_bound_to_one_target)
    #[flux_rs::spec(fn(&mut Self, &mut Shared, Target, u32) -> Result<(), GlError>)]
    pub fn bind(&mut self, shared: &mut Shared, target: Target, name: u32) -> Result<(), GlError> {
        let key = if name == 0 { None } else { Some(shared.textures.take(name, target)?) };
        self.settle(shared, target);
        if let Some(old) = core::mem::replace(self.keys.get_mut(target), key) {
            shared.textures.leave(old);
        }
        *self.held.get_mut(target) = Held { name, params: self.object(shared, target).params };
        Ok(())
    }

    /// 名前 `names` のテクスチャを消す (glDeleteTextures)。
    ///
    /// # 契約
    /// - 後: 0 と使っていない名前は飛ばす。今の名前を消すと、初めのテクスチャが今のものになる @test(sake-gl texture::tests::deleted_names_are_free_again)
    #[flux_rs::spec(fn(&mut Self, &mut Shared, &[u32]))]
    pub fn delete(&mut self, shared: &mut Shared, names: &[u32]) {
        for name in names {
            if shared.textures.remove(*name) {
                self.on_each_unit(|textures| {
                    for target in Target::ALL {
                        if textures.held.get(*target).name == *name {
                            textures.unbind(shared, *target);
                        }
                    }
                });
            }
        }
    }

    /// 初めのテクスチャを、種類 `target` の今のものにする。
    ///
    /// # 契約
    /// - 後: 名前は 0 @test(sake-gl texture::tests::deleted_names_are_free_again)
    pub(crate) fn unbind(&mut self, shared: &mut Shared, target: Target) {
        self.settle(shared, target);
        if let Some(old) = self.keys.get_mut(target).take() {
            shared.textures.leave(old);
        }
        *self.held.get_mut(target) = Held { name: 0, params: self.defaults.get(target).params };
    }

    /// 名前 `names` のテクスチャの優先度を、順の同じ `priorities` にする (glPrioritizeTextures)。
    ///
    /// # 契約
    /// - 後: テクスチャを持たない名前は飛ばす。優先度は 0 から 1 @test(sake-gl texture::tests::parameters_are_read_back)
    #[flux_rs::spec(fn(&mut Self, &mut Shared, &[u32], &[f32]))]
    pub fn prioritize(&mut self, shared: &mut Shared, names: &[u32], priorities: &[f32]) {
        for (name, priority) in names.iter().zip(priorities) {
            let priority = priority.clamp(0.0, 1.0);
            let Some(object) = shared.textures.find(*name).and_then(|key| shared.textures.get_mut(key)) else { continue };
            object.params.priority = priority;
            let held = self.held.get_mut(object.target);
            if held.name == *name {
                held.params.priority = priority;
            }
        }
    }

    /// 積んだ値 `saved` に戻す (glPopAttrib)。
    ///
    /// # 契約
    /// - 拒む: 別の種類のテクスチャになった名前は [`GlError::InvalidOperation`]
    /// - 後: 名前と、そのテクスチャの値が戻る @test(sake-gl texture::tests::popped_attributes_bind_again)
    /// - 失敗: 変えうる self, shared — 名前と値は戻り、今のテクスチャだけが替わらない @test(sake-gl texture::tests::popped_attributes_bind_again)
    pub fn give_back(&mut self, shared: &mut Shared, saved: &Pair<Held>) -> Result<(), GlError> {
        let mut bound = Ok(());
        for target in Target::ALL {
            let held = *saved.get(*target);
            if self.held.get(*target).name != held.name {
                bound = bound.and(self.bind(shared, *target, held.name));
            }
            *self.held.get_mut(*target) = held;
        }
        bound
    }

    /// 単位の番号の順に積んだ値 `saved` に戻す。積んだ後に使った単位は、初めのテクスチャに戻る。
    ///
    /// # 契約
    /// - 拒む: 別の種類のテクスチャになった名前は [`GlError::InvalidOperation`]
    /// - 後: 単位ごとの名前と値が戻り、今の単位は同じ @test(sake-gl texture::tests::popped_attributes_bind_again)
    /// - 失敗: 変えうる self, shared — 名前と値は戻り、今のテクスチャだけが替わらない @test(sake-gl texture::tests::popped_attributes_bind_again)
    pub fn give_back_all(&mut self, shared: &mut Shared, saved: &[Pair<Held>]) -> Result<(), GlError> {
        let active = self.active;
        let used = saved.len().max(self.used_units());
        let mut bound = Ok(());
        for (unit, at) in (0u32..).zip(0..used) {
            self.switch_unit(unit);
            let held = saved.get(at).copied().absent_with(Absent::PastEnd, || Pair { line: Held { name: 0, params: self.defaults.line.params }, plane: Held { name: 0, params: self.defaults.plane.params } });
            bound = bound.and(self.give_back(shared, &held));
        }
        self.switch_unit(active);
        bound
    }

    /// 単位の番号の順の名前と値を、束ねるテクスチャを替えずに置く (wglCopyContext)。
    ///
    /// # 契約
    /// - 後: 単位ごとの名前と値だけが `copied` になる @test(sake-gl held::tests::copies_are_placed_when_first_made_current)
    pub fn place_held(&mut self, copied: &[Pair<Held>]) {
        let active = self.active;
        for (unit, held) in (0u32..).zip(copied) {
            self.switch_unit(unit);
            self.held = *held;
        }
        self.switch_unit(active);
    }

    /// 文脈が無くなるので、今のテクスチャを手放す (wglDeleteContext)。
    ///
    /// # 契約
    /// - 後: 名前も、使う他の文脈も無いテクスチャは片付く @test(sake-gl texture::tests::deleted_textures_stay_while_they_are_bound)
    pub(crate) fn release(&mut self, shared: &mut Shared) {
        self.on_each_unit(|textures| {
            for target in Target::ALL {
                textures.unbind(shared, *target);
            }
        });
    }

    /// 束ねを持つ単位を順に今の単位にして `each` を呼び、元の単位に戻す。
    fn on_each_unit<F: FnMut(&mut Textures)>(&mut self, mut each: F) {
        let active = self.active;
        for unit in (0u32..).take(self.used_units()) {
            self.switch_unit(unit);
            each(self);
        }
        self.switch_unit(active);
    }
}
