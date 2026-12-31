//! テクスチャ: 名前と画像と見つけ方と、色との合わせ方 (kikizake の opengl の tex-*、Windows 実機。規則は
//! docs/measured/opengl32.md)。

pub mod calls;
pub mod images;
pub mod load;
mod mipmap;
pub mod table;
pub mod blend;
pub mod cloth;
pub mod direct;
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

mod binding;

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
    pub line: T,
    /// 二次元のもの。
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
    pub name: u32,
    /// 値。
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
    pub held: Pair<Held>,
    /// 今のテクスチャの番号。初めのテクスチャなら `None`。
    keys: Pair<Option<Key>>,
    /// 初めのテクスチャ。
    defaults: Pair<Object>,
    /// 確かめただけの画像の大きさと形式。
    proxies: Pair<[Tried; LEVELS]>,
    /// 確かめただけの色の表の大きさと形式。
    tables: Pair<Shape>,
    /// 今の単位。
    active: u32,
    /// 単位の番号ごとの仕舞ってある束ね。今の単位の欄は使わず、並びの先の単位は初めの束ね。
    parked: Vec<Bound>,
}

/// 一つの単位の持つ、テクスチャの束ね。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Bound {
    /// 今の名前と値。
    pub held: Pair<Held>,
    /// 今のテクスチャの番号。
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
        active: 0,
        parked: Vec::new(),
    };

    /// 今の単位を `unit` 番にする。束ねを仕舞って、その単位のものを出す。
    ///
    /// # 契約
    /// - 後: 元の単位に戻せば元の束ね @test(sake-gl texture::tests::units_keep_their_own_names)
    pub fn switch_unit(&mut self, unit: u32) {
        let from = crate::number::index(self.active);
        if unit == self.active {
            return;
        }
        if self.parked.len() <= from {
            self.parked.resize(from.saturating_add(1), Bound::START);
        }
        let held = self.bound();
        if let Some(slot) = self.parked.get_mut(from) {
            *slot = held;
        }
        let Bound { held, keys } = self.bound_at(unit);
        self.held = held;
        self.keys = keys;
        self.active = unit;
    }

    /// 今の単位の束ね。
    ///
    /// # 契約
    /// - 後: 今の名前と値と番号 @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub const fn bound(&self) -> Bound {
        Bound { held: self.held, keys: self.keys }
    }

    /// 単位 `unit` の束ね。
    ///
    /// # 契約
    /// - 後: 今の単位なら今の束ね、他は仕舞ってある束ね @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub fn bound_at(&self, unit: u32) -> Bound {
        if unit == self.active {
            self.bound()
        } else {
            self.parked.get(crate::number::index(unit)).copied().absent(Absent::NotFound, Bound::START)
        }
    }

    /// 束ねを持ったことのある単位の数。
    ///
    /// # 契約
    /// - 後: この数より先の単位は初めの束ね @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub fn used_units(&self) -> usize {
        self.parked.len().max(crate::number::index(self.active).saturating_add(1))
    }

    /// 単位の番号の順の、名前と値 (glPushAttrib と wglCopyContext が写す)。
    ///
    /// # 契約
    /// - 後: [`Textures::used_units`] 個 @test(sake-gl texture::tests::popped_attributes_bind_again)
    #[must_use]
    pub fn all_held(&self) -> Vec<Pair<Held>> {
        (0u32..).take(self.used_units()).map(|unit| self.bound_at(unit).held).collect()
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
