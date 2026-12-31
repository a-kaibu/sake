//! 乱数の入力で性質を確かめる。

use sake_geom::Size;
use proptest::prelude::*;

use sake_num::{Absent, OrAbsent};

use super::Context;
use crate::command::{Command, Given};
use crate::enable::{Cap, Mask};
use crate::error::GlError;
use crate::format::Number;
use crate::shared::Shared;
use crate::texture::Target;

fn context() -> Context {
    Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 })
}

fn errors() -> impl Strategy<Value = GlError> {
    prop_oneof![Just(GlError::InvalidEnum), Just(GlError::InvalidValue), Just(GlError::InvalidOperation), Just(GlError::StackOverflow)]
}

proptest! {
    #[test]
    fn units_and_their_state_come_back(on in any::<[bool; 2]>(), unit in 0u32..8, later in 0u32..160, coords in proptest::collection::vec(-4i8..4, 0..5), mode in prop_oneof![Just(260.0f32), Just(8448.0)]) {
        let mut context = context();
        let shared = Shared::default();
        let next = unit.wrapping_add(1) % 8;
        for (at, on) in [unit, next].into_iter().zip(on) {
            context.activate(at);
            context.groups.enables.switch(Cap::Texture2d, on);
        }
        let saved = context.groups;
        // どの単位にいても、積んだものは単位ごとに戻る。
        context.activate(later);
        context.groups.enables.switch(Cap::Texture2d, !context.groups.enables.has(Cap::Texture2d));
        context.groups.restore(&saved, Mask(0x2000));
        prop_assert_eq!(context.groups.units.active, later);
        let of = |unit: u32| context.groups.unit(crate::number::index(unit)).map(|own| own.enables.has(Cap::Texture2d));
        for (at, on) in [unit, next].into_iter().zip(on) {
            // 固定機能の状態を持たない単位で変えたものは残らないので、持つ単位だけを比べる。
            prop_assert_eq!(of(at), Some(on));
        }
        // 束ねの指すテクスチャは、束ねの種類のもの。
        let bound = context.textures.bound();
        prop_assert_eq!(context.textures.object_of(&shared, &bound, Target::Plane).target, Target::Plane);
        let values: Vec<f32> = coords.iter().map(|value| f32::from(*value)).collect();
        let Command::MultiTexCoord(word, filled) = Command::multi_tex_coord(unit, &values) else { return Err(TestCaseError::fail("coords")) };
        prop_assert_eq!((word, filled.first().copied(), filled.last().copied()), (unit, Some(values.first().copied().absent(Absent::Omitted, 0.0)), Some(values.get(3).copied().absent(Absent::Omitted, 1.0))));
        prop_assert_eq!(Command::TexEnv(0x2300, 0x2200, Given::One(mode)).is_modern(), mode == 260.0);
    }

    #[test]
    fn replayed_errors_replace_only_invalid_operations(before in proptest::option::of(errors()), error in errors()) {
        let mut context = context();
        if let Some(before) = before {
            context.record(before);
        }
        context.replay(error);
        let expected = match before {
            None | Some(GlError::InvalidOperation) => error,
            Some(kept) => kept,
        };
        prop_assert_eq!(context.error, Some(expected));
    }

    /// 赤をずらすときだけ、画像の持たない成分の値を覚える。
    #[test]
    fn settled_transfers_remember_the_missing_parts(bias in prop_oneof![Just(0.0f32), 0.01f32..1.0]) {
        let mut context = context();
        context.apply(&mut Shared::default(), &Command::PixelTransfer(0xd15, bias)).unwrap();
        context.settle_transfer();
        prop_assert_eq!(context.absent, (bias != 0.0).then_some([bias, 0.0, 0.0, 1.0]));
    }
}
