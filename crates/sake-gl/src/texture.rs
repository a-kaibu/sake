//! テクスチャ: 名前と画像と見つけ方と、色との合わせ方 (kikizake の opengl の tex-*、Windows 実機。規則は
//! docs/measured/opengl32.md)。

pub mod blend;
pub mod cloth;
pub mod coords;
pub mod level;
pub mod library;
pub mod object;
pub mod palette;
pub mod upload;
pub mod weave;

use crate::query::Ask;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::context::Context;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::number::truncated;
use crate::shared::Shared;
use crate::texture::level::Tried;
use crate::texture::library::Key;
use crate::texture::object::{Object, Params};
use crate::texture::palette::Shape;
use crate::value::Value;

/// 段の数 (一辺 1024 から 1 まで)。
pub const LEVELS: usize = 11;
/// 最も大きい一辺 (GL_MAX_TEXTURE_SIZE)。
pub const LARGEST: u32 = 1024;

/// 255 の逆数。
pub(crate) const INVERSE: f32 = 1.0 / 255.0;

/// 数 `value` の表す列挙の語。
///
/// # 契約
/// - 後: 0 へ寄せた整数の語 @test(sake-gl texture::tests::environments_are_read_back)
pub(crate) const fn chosen(value: f32) -> u32 {
    truncated(value).cast_unsigned()
}

gl_enum! {
    /// テクスチャの種類。
    Target {
        /// 一次元。
        Line = 0xde0,
        /// 二次元。
        Plane = 0xde1,
    }
}

gl_enum! {
    /// 画像を持たずに、作れるかだけを確かめる種類 (GL_PROXY_TEXTURE)。
    Proxy {
        /// 一次元。
        Line = 0x8063,
        /// 二次元。
        Plane = 0x8064,
    }
}

impl Proxy {
    /// 代わりに確かめる種類。
    ///
    /// # 契約
    /// - 後: 同じ次元の種類 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    #[must_use]
    pub const fn target(self) -> Target {
        match self {
            Proxy::Line => Target::Line,
            Proxy::Plane => Target::Plane,
        }
    }
}

/// 種類ごとの一つずつの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pair<T> {
    /// 一次元のもの。
    #[save(1)]
    pub line: T,
    /// 二次元のもの。
    #[save(2)]
    pub plane: T,
}

impl<T> Pair<T> {
    /// 種類 `target` の値。
    ///
    /// # 契約
    /// - 後: その種類の値 @test(sake-gl texture::tests::names_are_bound_to_one_target)
    #[must_use]
    pub const fn get(&self, target: Target) -> &T {
        match target {
            Target::Line => &self.line,
            Target::Plane => &self.plane,
        }
    }

    /// 種類 `target` の値を変えるもの。
    ///
    /// # 契約
    /// - 後: その種類の値 @test(sake-gl texture::tests::names_are_bound_to_one_target)
    pub const fn get_mut(&mut self, target: Target) -> &mut T {
        match target {
            Target::Line => &mut self.line,
            Target::Plane => &mut self.plane,
        }
    }
}

/// 今のテクスチャの、名前と見つけ方の値 (GL_TEXTURE_BIT。glPushAttrib と wglCopyContext が写す)。
///
/// 値は文脈の写しで、描くときと、別のテクスチャに替えるときに、テクスチャ ([`Object`]) に戻る。画像はいつもテクスチャのもの。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Held {
    /// 名前 (0 は初めのテクスチャ)。
    #[save(1)]
    pub name: u32,
    /// 値。
    #[save(2)]
    pub params: Params,
}

impl Held {
    /// 作ったときの値。
    ///
    /// # 契約
    /// - 後: 名前 0 の、初めの値 @test(sake-gl texture::tests::names_are_bound_to_one_target)
    const START: Held = Held { name: 0, params: Params::START };
}

/// 文脈の持つテクスチャの状態。名前の付いたテクスチャは [`Shared`] にある。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Textures {
    /// 今の名前と値。
    #[save(1)]
    pub held: Pair<Held>,
    /// 今のテクスチャの番号。初めのテクスチャなら `None`。
    #[save(2)]
    keys: Pair<Option<Key>>,
    /// 初めのテクスチャ。
    #[save(3)]
    defaults: Pair<Object>,
    /// 確かめただけの画像の大きさと形式。
    #[save(4, absent = Textures::START.proxies)]
    proxies: Pair<[Tried; LEVELS]>,
    /// 確かめただけの色の表の大きさと形式。
    #[save(5, absent = Textures::START.tables)]
    tables: Pair<Shape>,
    /// 今の単位でない方の、名前と値と番号。
    #[save(6, absent = Bound::START)]
    other: Bound,
}

/// 一つの単位の持つ、テクスチャの束ね。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Bound {
    /// 今の名前と値。
    #[save(1)]
    pub held: Pair<Held>,
    /// 今のテクスチャの番号。
    #[save(2)]
    keys: Pair<Option<Key>>,
}

impl Bound {
    /// 作ったときの束ね。
    const START: Bound = Bound { held: Pair { line: Held::START, plane: Held::START }, keys: Pair { line: None, plane: None } };
}

impl Textures {
    /// 作ったときの状態。
    ///
    /// # 契約
    /// - 後: 名前は 0 で、画像は無い @test(sake-gl texture::tests::names_are_bound_to_one_target)
    pub const START: Textures = Textures {
        held: Pair { line: Held::START, plane: Held::START },
        keys: Pair { line: None, plane: None },
        defaults: Pair { line: Object::new(Target::Line), plane: Object::new(Target::Plane) },
        proxies: Pair { line: [Tried::Never; LEVELS], plane: [Tried::Never; LEVELS] },
        tables: Pair { line: Shape::START, plane: Shape::START },
        other: Bound::START,
    };

    /// 単位を替えるので、二つの束ねを入れ替える。
    ///
    /// # 契約
    /// - 後: 二度呼べば元に戻る @test(sake-gl texture::tests::units_keep_their_own_names)
    pub const fn switch_unit(&mut self) {
        core::mem::swap(&mut self.held, &mut self.other.held);
        core::mem::swap(&mut self.keys, &mut self.other.keys);
    }

    /// 今の単位の束ね。
    ///
    /// # 契約
    /// - 後: 今の名前と値と番号 @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub const fn bound(&self) -> Bound {
        Bound { held: self.held, keys: self.keys }
    }

    /// 今の単位でない方の束ね。
    ///
    /// # 契約
    /// - 後: 仕舞ってある束ね @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub const fn other_bound(&self) -> Bound {
        self.other
    }

    /// 束ね `bound` の、種類 `target` の今のテクスチャ。
    ///
    /// # 契約
    /// - 後: 名前の付いたものならそれ、他は初めのもの @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub fn object_of<'a>(&'a self, shared: &'a Shared, bound: &Bound, target: Target) -> &'a Object {
        bound.keys.get(target).and_then(|key| shared.textures.get(key)).absent_with(Absent::NotFound, || self.defaults.get(target))
    }

    /// 種類 `target` の今のテクスチャ。
    ///
    /// # 契約
    /// - 後: 名前の付いたものを今のものにしていればそれ、していなければ初めのもの @test(sake-gl texture::tests::names_are_bound_to_one_target)
    #[must_use]
    pub fn object<'a>(&'a self, shared: &'a Shared, target: Target) -> &'a Object {
        self.keys.get(target).and_then(|key| shared.textures.get(key)).absent_with(Absent::NotFound, || self.defaults.get(target))
    }

    /// 種類 `target` の今のテクスチャを変えるもの。
    ///
    /// # 契約
    /// - 後: [`Textures::object`] と同じもの @test(sake-gl texture::tests::names_are_bound_to_one_target)
    pub(crate) fn object_mut<'a>(&'a mut self, shared: &'a mut Shared, target: Target) -> &'a mut Object {
        self.keys.get(target).and_then(|key| shared.textures.get_mut(key)).absent_with(Absent::NotFound, || self.defaults.get_mut(target))
    }

    /// 種類 `target` の、確かめただけの画像 `level` を `looks` にする。
    ///
    /// # 契約
    /// - 後: その段だけが変わる @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    #[flux_rs::spec(fn(&mut Self, Target, usize, Tried))]
    pub(crate) fn note(&mut self, target: Target, level: usize, looks: Tried) {
        if let Some(slot) = self.proxies.get_mut(target).get_mut(level) {
            *slot = looks;
        }
    }

    /// 種類 `target` の今の値を、今のテクスチャに戻す。
    ///
    /// # 契約
    /// - 後: 他の文脈は、今の値をこのテクスチャの値として受け取る @test(sake-gl texture::tests::values_reach_other_contexts_when_another_name_is_bound)
    pub fn settle(&mut self, shared: &mut Shared, target: Target) {
        let Held { params, .. } = *self.held.get(target);
        self.object_mut(shared, target).params = params;
    }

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
                for target in Target::ALL {
                    if self.held.get(*target).name == *name {
                        self.unbind(shared, *target);
                    }
                }
                self.switch_unit();
                for target in Target::ALL {
                    if self.held.get(*target).name == *name {
                        self.unbind(shared, *target);
                    }
                }
                self.switch_unit();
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

    /// 文脈が無くなるので、今のテクスチャを手放す (wglDeleteContext)。
    ///
    /// # 契約
    /// - 後: 名前も、使う他の文脈も無いテクスチャは片付く @test(sake-gl texture::tests::deleted_textures_stay_while_they_are_bound)
    pub(crate) fn release(&mut self, shared: &mut Shared) {
        for _ in 0..2 {
            for target in Target::ALL {
                self.unbind(shared, *target);
            }
            self.switch_unit();
        }
    }
}

/// GL_TEXTURE_RESIDENT。
const RESIDENT: u32 = 0x8067;

impl Context {
    /// 今のテクスチャの値 (glGetTexParameter)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない語は [`GlError::InvalidEnum`]
    /// - 後: 縁の色と優先度は成分の値、他は語 @test(sake-gl texture::tests::parameters_are_read_back)
    pub fn texture_value(&self, shared: &Shared, Ask { of: target, name }: Ask) -> Result<Vec<Value>, GlError> {
        self.outside()?;
        let target = Target::new(target).ok_or(GlError::InvalidEnum)?;
        if name == RESIDENT { Ok(vec![Value::Int(i32::from(self.textures.object(shared, target).resident))]) } else { self.textures.held.get(target).params.get(name) }
    }

    /// 段の値 (glGetTexLevelParameter)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない語は [`GlError::InvalidEnum`]、段の無い番号は [`GlError::InvalidValue`]
    /// - 後: 画像の無い段は大きさ 0 で成分 1 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    pub fn level_value(&self, shared: &Shared, Ask { of: target, name }: Ask, level: i32) -> Result<Vec<Value>, GlError> {
        self.outside()?;
        let place = upload::Place::new(target)?;
        let level = upload::numbered(level)?;
        let looks = match place {
            upload::Place::Bound(target) => self.textures.object(shared, target).level(level).map(|image| Tried::Fits(image.looks())).absent(Absent::NotFound, Tried::Never),
            upload::Place::Proxy(proxy) => self.textures.proxies.get(proxy.target()).get(level).copied().absent(Absent::PastEnd, Tried::Never),
        };
        looks.value(place.target(), name).map(|value| vec![value])
    }
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;
