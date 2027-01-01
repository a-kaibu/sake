//! テクスチャの試験。

use sake_geom::Size;
use crate::query::Ask;
use crate::command::{Command, Given};
use crate::context::Context;
use crate::enable::{Cap, Mask};
use crate::error::GlError;
use crate::format::Number;
use crate::matrix::Matrix;
use crate::shared::Shared;
use crate::texture::blend::Env;
use crate::texture::coords::{GenChange, Gens, Source};
use crate::texture::object::{Grow, Params};
use crate::texture::{Target, library};
use crate::value::Value;

/// GL_TEXTURE_2D。
const TWO: u32 = 0xde1;

/// 文脈と、共にするもの。
pub(super) struct Loom {
    pub(super) context: Context,
    pub(super) shared: Shared,
}

impl Loom {
    pub(super) fn new() -> Loom {
        Loom { context: Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 }), shared: Shared::default() }
    }

    pub(super) fn apply(&mut self, command: &Command) -> Result<(), GlError> {
        self.context.apply(&mut self.shared, command)
    }

    pub(super) fn with(mut self, commands: &[Command]) -> Loom {
        for command in commands {
            self.apply(command).unwrap();
        }
        self
    }

    /// 名前 1 の見つけ方を変えた文脈と、まだ初めの値を見ている他の文脈。
    pub(super) fn watched() -> (Loom, Context) {
        let mut loom = Loom::new().with(&[Command::BindTexture(TWO, 1), Command::TexParameter(TWO, 0x2800, Given::One(9728.0))]);
        let mut other = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
        assert_eq!(loom.seen(&mut other), Params::START);
        (loom, other)
    }

    /// 他の文脈 `other` から見た、名前 1 の見つけ方。
    pub(super) fn seen(&mut self, other: &mut Context) -> Params {
        other.textures.bind(&mut self.shared, Target::Plane, 1).unwrap();
        let params = other.textures.held.get(Target::Plane).params;
        other.textures.bind(&mut self.shared, Target::Plane, 0).unwrap();
        params
    }

    fn bound(&self) -> [u32; 2] {
        [Target::Line, Target::Plane].map(|target| self.context.textures.held.get(target).name)
    }

    fn grow(&self) -> Grow {
        self.context.textures.held.get(Target::Plane).params.grow
    }
}

#[test]
fn environments_are_read_back() {
    let mut env = Env::START;
    assert_eq!(env.get(Ask { of: 0x2300, name: 0x2200 }), Ok(vec![Value::Int(0x2100)]));
    env.set(Ask { of: 0x2300, name: 0x2200 }, Given::One(f32::from(0x2101u16))).unwrap();
    env.set(Ask { of: 0x2300, name: 0x2201 }, Given::Many([2.0, -1.0, 1.0, 0.0])).unwrap();
    assert_eq!(env.get(Ask { of: 0x2300, name: 0x2200 }), Ok(vec![Value::Int(0x2101)]));
    let color: Vec<_> = env.get(Ask { of: 0x2300, name: 0x2201 }).unwrap().into_iter().map(Value::float).collect();
    assert_eq!(color, [1.0, 0.0, 1.0, 0.0]);
    let before = env;
    for (target, name, value) in [(0x2301, 0x2200, Given::One(8448.0)), (0x2300, 0x2202, Given::One(8448.0)), (0x2300, 0x2200, Given::One(1.0)), (0x2300, 0x2201, Given::One(1.0))] {
        assert_eq!(env.set(Ask { of: target, name }, value), Err(GlError::InvalidEnum));
    }
    assert_eq!((env, env.get(Ask { of: 0x2301, name: 0x2200 })), (before, Err(GlError::InvalidEnum)));
}

#[test]
fn coordinates_are_generated() {
    let mut gens = Gens::START;
    let twice = Matrix::IDENTITY.scaled(2.0, 2.0, 2.0);
    let source = Source { place: [1.0, 2.0, 3.0, 1.0], eye: [0.0, 0.0, -2.0, 1.0], normal: [0.0, 0.0, 1.0] };
    let held = [9.0; 4];
    // 目の座標の面でない値に混ざれば、答えが NaN になる行列。
    let spoiled = Matrix([[f32::NAN; 4]; 4]);
    assert_eq!(gens.made(held, [false; 4], &source), held);
    assert_eq!(gens.made(held, [true, true, false, false], &source), [0.0, 0.0, 9.0, 9.0]);
    gens.set(GenChange::new(Ask { of: 0x2000, name: 0x2500 }, Given::One(9217.0)).unwrap().seen(|| spoiled));
    gens.set(GenChange::new(Ask { of: 0x2000, name: 0x2501 }, Given::Many([1.0, 1.0, 1.0, 1.0])).unwrap().seen(|| spoiled));
    gens.set(GenChange::new(Ask { of: 0x2001, name: 0x2502 }, Given::Many([0.0, 0.0, 1.0, 1.0])).unwrap().seen(|| twice));
    assert_eq!(gens.made(held, [true, true, false, false], &source), [7.0, -3.0, 9.0, 9.0]);
    // 正面を向いた面の、球の絵の中央。
    gens.set(GenChange::new(Ask { of: 0x2000, name: 0x2500 }, Given::One(9218.0)).unwrap().seen(|| spoiled));
    gens.set(GenChange::new(Ask { of: 0x2001, name: 0x2500 }, Given::One(9218.0)).unwrap().seen(|| spoiled));
    assert_eq!(gens.made(held, [true, true, false, false], &source), [0.5, 0.5, 9.0, 9.0]);
    assert_eq!(gens.get(Ask { of: 0x2001, name: 0x2502 }), Ok([0.0, 0.0, 2.0, 1.0].map(Value::Float).to_vec()));
    assert_eq!((gens.get(Ask { of: 0x2000, name: 0x2500 }), gens.get(Ask { of: 0x2000, name: 0x2501 })), (Ok(vec![Value::Int(0x2402)]), Ok([1.0; 4].map(Value::Float).to_vec())));
    for (axis, name, value) in [(0x1fff, 0x2500, Given::One(9217.0)), (0x2000, 0x2503, Given::One(9217.0)), (0x2002, 0x2500, Given::One(9218.0)), (0x2000, 0x2501, Given::One(1.0))] {
        assert_eq!(GenChange::new(Ask { of: axis, name }, value), Err(GlError::InvalidEnum));
    }
}

#[test]
fn raster_positions_take_generated_coordinates() {
    let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
    for command in [
        Command::TexCoord([1.0, 2.0, 3.0, 4.0]), Command::Enable(Cap::TextureGenT.word(), true), Command::TexGen(0x2001, 0x2500, Given::One(9217.0)), Command::TexGen(0x2001, 0x2501, Given::Many([4.0, 0.0, 0.0, 1.0])),
        Command::MatrixMode(0x1702), Command::Scale([2.0, 0.5, 1.0]),
    ] {
        context.apply(&mut Shared::default(), &command).unwrap();
    }
    context.move_raster([0.5, 0.0, 0.0, 1.0], 8);
    assert_eq!(context.groups.current.raster.coords[0], [2.0, 1.5, 3.0, 4.0]);
}

#[test]
fn parameters_are_read_back() {
    let mut loom = Loom::new().with(&[Command::BindTexture(TWO, 5), Command::TexParameter(TWO, 0x1004, Given::Many([2.0, 0.5, -1.0, 1.0]))]);
    let read = |loom: &Loom, name: u32| loom.context.texture_value(&loom.shared, Ask { of: TWO, name }).map(|values| values.into_iter().map(Value::float).collect::<Vec<_>>());
    assert_eq!(read(&loom, 0x1004), Ok(vec![1.0, 0.5, 0.0, 1.0]));
    assert_eq!([0x2800, 0x2801, 0x2802, 0x2803, 0x8066].map(|name| read(&loom, name)), [9729.0, 9986.0, 10497.0, 10497.0, 1.0].map(|value| Ok(vec![value])));
    let before = loom.context.textures.held;
    for (name, value) in [(0x1004, Given::One(1.0)), (0x2800, Given::One(9984.0)), (0x2802, Given::One(1.0)), (0x8067, Given::One(1.0))] {
        assert_eq!(loom.apply(&Command::TexParameter(TWO, name, value)), Err(GlError::InvalidEnum));
    }
    assert_eq!((loom.context.textures.held, read(&loom, 0x2804)), (before, Err(GlError::InvalidEnum)));
    // 優先度は、今のものにも、そうでない名前にも届く。名前の無いものは飛ばす。
    loom.apply(&Command::BindTexture(TWO, 6)).unwrap();
    loom.context.textures.prioritize(&mut loom.shared, &[6, 0, 9, 5], &[0.25, 1.0, 1.0, 7.0]);
    assert_eq!(read(&loom, 0x8066), Ok(vec![0.25]));
    loom.apply(&Command::BindTexture(TWO, 5)).unwrap();
    assert_eq!((read(&loom, 0x8066), read(&loom, 0x8067)), (Ok(vec![1.0]), Ok(vec![0.0])));
}

#[test]
fn names_are_bound_to_one_target() {
    let mut loom = Loom::new();
    assert_eq!((loom.bound(), loom.shared.textures.find(7)), ([0, 0], None));
    loom.apply(&Command::BindTexture(TWO, 7)).unwrap();
    loom.apply(&Command::TexParameter(TWO, 0x2800, Given::One(9728.0))).unwrap();
    assert_eq!((loom.apply(&Command::BindTexture(0xde0, 7)), loom.bound()), (Err(GlError::InvalidOperation), [0, 7]));
    assert_eq!([0x8068, 0x8069].map(|name| loom.context.of_names(name)), [Some(vec![Value::Int(0)]), Some(vec![Value::Int(7)])]);
    loom.apply(&Command::BindTexture(TWO, 0)).unwrap();
    assert_eq!((loom.bound(), loom.grow()), ([0, 0], Grow::Linear));
    loom.apply(&Command::BindTexture(TWO, 7)).unwrap();
    assert_eq!(loom.grow(), Grow::Nearest);
    let key = loom.shared.textures.find(7).unwrap();
    assert_eq!(loom.shared.textures.get(key).map(|object| object.target), Some(Target::Plane));
    assert!(loom.shared.textures.get_mut(key).is_some());
}

#[test]
fn names_come_in_one_run() {
    assert_eq!(library::run([1, 2, 5].into_iter(), 2), 3);
    assert_eq!(library::run([1, 2, 5].into_iter(), 3), 6);
    let mut textures = Shared::default().textures;
    assert!(textures.is_empty());
    textures.hand_out(1..4);
    assert_eq!((textures.free(1), textures.find(1), textures.is_empty()), (4, None, false));
}

#[test]
fn deleted_names_are_free_again() {
    let mut loom = Loom::new().with(&[Command::BindTexture(TWO, 1), Command::BindTexture(0xde0, 2)]);
    loom.context.textures.delete(&mut loom.shared, &[0, 9, 1]);
    assert_eq!((loom.bound(), loom.shared.textures.free(1)), ([2, 0], 1));
}

#[test]
fn deleted_textures_stay_while_they_are_bound() {
    let (mut loom, mut other) = (Loom::new().with(&[Command::BindTexture(TWO, 1)]), Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 }));
    other.textures.bind(&mut loom.shared, Target::Plane, 1).unwrap();
    let old = loom.shared.textures.find(1).unwrap();
    other.textures.delete(&mut loom.shared, &[1]);
    assert_eq!((loom.bound(), loom.shared.textures.find(1)), ([0, 1], None));
    // 同じ名前でも、作り直したものは別のテクスチャ。
    other.textures.bind(&mut loom.shared, Target::Plane, 1).unwrap();
    assert_ne!(loom.shared.textures.find(1), Some(old));
    loom.context.textures.release(&mut loom.shared);
    assert!(loom.shared.textures.get(old).is_none());
}

#[test]
fn values_reach_other_contexts_when_another_name_is_bound() {
    let (mut loom, mut other) = Loom::watched();
    loom.apply(&Command::BindTexture(TWO, 0)).unwrap();
    assert_eq!(loom.seen(&mut other), Params { grow: Grow::Nearest, ..Params::START });
}

#[test]
fn popped_attributes_bind_again() {
    let mut loom = Loom::new().with(&[Command::BindTexture(TWO, 1), Command::TexParameter(TWO, 0x2800, Given::One(9728.0))]);
    loom.context.push_attributes(Mask(0x40000)).unwrap();
    let mut loom = loom.with(&[Command::TexParameter(TWO, 0x2800, Given::One(9729.0)), Command::BindTexture(TWO, 2)]);
    loom.context.pop_attributes(&mut loom.shared).unwrap();
    assert_eq!((loom.bound(), loom.grow()), ([0, 1], Grow::Nearest));
    // 一次元になった名前は、名前だけが戻る。
    loom.context.push_attributes(Mask(0x40000)).unwrap();
    loom.context.textures.delete(&mut loom.shared, &[1]);
    loom.apply(&Command::BindTexture(0xde0, 1)).unwrap();
    assert_eq!((loom.context.pop_attributes(&mut loom.shared), loom.bound()), (Err(GlError::InvalidOperation), [0, 1]));
}

/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;

    use super::{Loom, TWO};
    use crate::command::Command;
    use crate::error::GlError;
    use crate::query::Ask;
    use crate::value::Value;

    proptest! {
        /// アルファのある色のテクスチャは、混ぜても描ける。
        #[test]
        fn textures_with_alpha_are_always_worn(enabled in any::<bool>(), blended in any::<bool>()) {
            let mut loom = Loom::new().with(&[Command::Enable(TWO, enabled), Command::Enable(0x0be2, blended)]);
            loom.load(0, 0x1908, [1, 1], &[[0.5; 4]]);
            prop_assert_eq!(loom.context.cloth(&loom.shared).is_some(), enabled);
        }

        #[test]
        fn priorities_are_held_to_one(name in 1u32..100, priority in -2.0f32..3.0) {
            let mut loom = Loom::new().with(&[Command::BindTexture(TWO, name)]);
            loom.context.textures.prioritize(&mut loom.shared, &[name, 0], &[priority, 1.0]);
            prop_assert_eq!(loom.context.texture_value(&loom.shared, Ask { of: TWO, name: 0x8066 }), Ok(vec![Value::Color(priority.clamp(0.0, 1.0))]));
        }

        #[test]
        fn texture_values_need_a_known_target(word in any::<u32>()) {
            let loom = Loom::new();
            let answer = loom.context.texture_value(&loom.shared, Ask { of: word, name: 0x8066 });
            prop_assert_eq!(answer.is_err(), word != TWO && word != 0xde0);
        }

        #[test]
        fn levels_tell_their_sizes(width in 0u32..5, height in 0u32..5) {
            let size = [1i32 << width, 1i32 << height];
            let mut loom = Loom::new();
            loom.load(0, 0x1908, size, &vec![[0.0; 4]; 1usize << width.saturating_add(height)]);
            let told = [0x1000, 0x1001].map(|name| loom.context.level_value(&loom.shared, Ask { of: TWO, name }, 0));
            prop_assert_eq!(told, size.map(|side| Ok(vec![Value::Int(side)])));
            prop_assert_eq!(loom.context.level_value(&loom.shared, Ask { of: TWO, name: 0x1000 }, -1), Err(GlError::InvalidValue));
        }
    }
}

#[test]
fn units_keep_their_own_names() {
    let mut loom = Loom::new().with(&[Command::BindTexture(TWO, 1)]);
    loom.apply(&Command::ActiveTexture(0x84c1)).unwrap();
    assert_eq!((loom.bound(), loom.context.textures.bound_at(0).held.plane.name), ([0, 0], 1));
    loom.apply(&Command::BindTexture(TWO, 2)).unwrap();
    // 他方の単位に束ねた名前を消すと、その単位も初めのテクスチャに戻る。
    loom.context.textures.delete(&mut loom.shared, &[1]);
    assert_eq!((loom.bound(), loom.context.textures.bound_at(0).held.plane.name), ([0, 2], 0));
    loom.apply(&Command::ActiveTexture(0x84c0)).unwrap();
    assert_eq!(loom.bound(), [0, 0]);
    assert_eq!(loom.apply(&Command::ActiveTexture(0x84c0 + 160)), Err(GlError::InvalidEnum));
}

#[test]
fn units_share_the_values_of_one_name() {
    let mut loom = Loom::new().with(&[Command::BindTexture(TWO, 5), Command::TexParameter(TWO, 0x2802, Given::One(10496.0))]);
    let wrap = |loom: &Loom| loom.context.texture_value(&loom.shared, Ask { of: TWO, name: 0x2802 }).map(|values| values.into_iter().map(Value::float).collect::<Vec<_>>());
    loom.context.textures.switch_unit(1);
    loom.apply(&Command::BindTexture(TWO, 5)).unwrap();
    assert_eq!(wrap(&loom), Ok(vec![10496.0]));
    loom.apply(&Command::TexParameter(TWO, 0x2802, Given::One(10497.0))).unwrap();
    loom.context.textures.switch_unit(0);
    assert_eq!(wrap(&loom), Ok(vec![10497.0]));
}
