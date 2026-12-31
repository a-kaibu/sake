//! 照会の答えを、インターフェイスの番号の文字列の表と、COM の照会の決まりと照らす。

use proptest::prelude::*;

use super::{Class, DEVICE_MEASURED, Face, MEASURED, NEWER_MEASURED, OWNER_MEASURED, UNKNOWN, Wanted, wanted};
use crate::Unmeasured;

const CLASSES: [Class; 25] = [
    Class::Factory, Class::Rectangle, Class::Rounded, Class::Ellipse, Class::Group, Class::Transformed, Class::Path, Class::Sink, Class::Stroke, Class::Block, Class::Device, Class::WindowTarget,
    Class::BitmapTarget, Class::DcTarget, Class::Context, Class::Bitmap, Class::Solid, Class::Linear, Class::Radial, Class::BitmapBrush, Class::Stops, Class::Renderer, Class::WicTarget, Class::Layer, Class::Effect,
];

/// 照会する番号: 測った番号と、でたらめな番号を混ぜる。
fn asked() -> impl Strategy<Value = u128> {
    let measured: Vec<u128> = MEASURED.iter().chain(&DEVICE_MEASURED).chain(&OWNER_MEASURED).chain(&NEWER_MEASURED).copied().collect();
    prop_oneof![8 => prop::sample::select(measured), 1 => any::<u128>()]
}

/// 番号の文字列 (レジストリの形) を、メモリの 16 バイトにする。
fn bytes(text: &str) -> [u8; 16] {
    let digits: String = text.chars().filter(|c| *c != '-').collect();
    let all = u128::from_str_radix(&digits, 16).unwrap().to_be_bytes();
    let [a, b, c, d, e, f, g, h, rest @ ..] = all;
    let [i, j, k, l, m, n, o, p] = rest;
    [d, c, b, a, f, e, h, g, i, j, k, l, m, n, o, p]
}

/// SDK の d2d1.h と d2d1_1.h の番号の文字列。
#[test]
fn the_numbers_are_those_of_the_headers() {
    for (class, text) in [
        (Class::Factory, "06152247-6f50-465a-9245-118bfd3b6007"),
        (Class::Factory, "bb12d362-daee-4b9a-aa1d-14ba401cfa1f"),
        (Class::Stroke, "2cd9069d-12e2-11dc-9fed-001143a055f9"),
        (Class::Bitmap, "a2296057-ea42-4099-983b-539fb6505426"),
        (Class::Device, "47dd575d-ac05-4cdd-8049-9b02cd16f44c"),
        (Class::Sink, "2cd9069f-12e2-11dc-9fed-001143a055f9"),
        (Class::Stops, "00000000-0000-0000-c000-000000000046"),
    ] {
        assert_eq!(wanted(class, bytes(text)), Ok(Wanted::Face(Face::Main)), "{class:?} {text}");
    }
}

/// インターフェイスの親: 図形は ID2D1Geometry を、工場と口の他は ID2D1Resource を継ぐ。
#[test]
fn objects_answer_their_parent_interfaces() {
    for class in CLASSES {
        let geometry = matches!(class, Class::Rectangle | Class::Rounded | Class::Ellipse | Class::Group | Class::Transformed | Class::Path);
        assert_eq!(wanted(class, bytes("2cd906a1-12e2-11dc-9fed-001143a055f9")) == Ok(Wanted::Face(Face::Main)), geometry, "{class:?}");
        assert_eq!(wanted(class, bytes("2cd90691-12e2-11dc-9fed-001143a055f9")) == Ok(Wanted::Face(Face::Main)), !matches!(class, Class::Factory | Class::Sink | Class::Renderer | Class::Effect), "{class:?}");
    }
    // エフェクトの ID2D1Resource は出力の画像が答える。
    assert_eq!(wanted(Class::Effect, bytes("2cd90691-12e2-11dc-9fed-001143a055f9")), Ok(Wanted::Face(Face::Output)));
}

/// 工場が直に作る物 (工場の他) では、描画先と装置の番号を測っていないので決めない。
#[test]
fn factory_objects_leave_device_numbers_open() {
    let made_by_factory = [Class::Rectangle, Class::Rounded, Class::Ellipse, Class::Group, Class::Transformed, Class::Path, Class::Sink, Class::Stroke, Class::Block];
    for class in made_by_factory {
        for iid in DEVICE_MEASURED.iter().chain(&OWNER_MEASURED) {
            assert_eq!(wanted(class, iid.to_le_bytes()), Err(Unmeasured::Interface), "{class:?} {iid:x}");
        }
    }
}

/// 新しい版: 工場・装置・文脈は自分の版だけを持ち、描画先は文脈の版に文脈のポインタで答える。
#[test]
fn newer_versions_belong_to_their_own_objects() {
    for (class, text) in [
        (Class::Factory, "677c9311-f36d-4b1f-ae86-86d1223ffd3a"),
        (Class::Device, "f07c8968-dd4e-4ba6-9cbd-eb6d3752dcbb"),
        (Class::Context, "ec891cf7-9b69-4851-9def-4e0915771e62"),
    ] {
        assert_eq!(wanted(class, bytes(text)), Ok(Wanted::Face(Face::Main)), "{class:?} {text}");
        for other in [Class::Factory, Class::Device, Class::Context].into_iter().filter(|other| *other != class) {
            assert_eq!(wanted(other, bytes(text)), Ok(Wanted::Refused), "{other:?} {text}");
        }
    }
    assert_eq!(wanted(Class::WindowTarget, bytes("ec891cf7-9b69-4851-9def-4e0915771e62")), Ok(Wanted::Face(Face::Context)));
    assert_eq!(wanted(Class::Rectangle, bytes("677c9311-f36d-4b1f-ae86-86d1223ffd3a")), Err(Unmeasured::Interface));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn answers_keep_the_rules_of_query_interface(class in prop::sample::select(CLASSES.to_vec()), iid in asked()) {
        let known = MEASURED.iter().chain(&DEVICE_MEASURED).chain(&OWNER_MEASURED).chain(&NEWER_MEASURED).any(|one| *one == iid);
        let answer = wanted(class, iid.to_le_bytes());
        match answer {
            // どのオブジェクトも IUnknown には作ったときのポインタで答える。
            _ if iid == UNKNOWN => prop_assert_eq!(answer, Ok(Wanted::Face(Face::Main))),
            Ok(Wanted::Face(Face::Main)) => prop_assert!(known),
            Ok(Wanted::Face(Face::Multithread)) => prop_assert_eq!(class, Class::Factory),
            Ok(Wanted::Face(Face::Context | Face::Interop)) => prop_assert!(class.is_target()),
            Ok(Wanted::Face(Face::Output)) => prop_assert_eq!(class, Class::Effect),
            // 拒むのは測った番号だけで、決めないのは測っていないか、その種類で測っていない番号だけ。
            Ok(Wanted::Refused) => prop_assert!(known),
            Err(what) => {
                prop_assert_eq!(what, Unmeasured::Interface);
                prop_assert!(!MEASURED.contains(&iid));
                prop_assert!(!(class.is_target() && known));
            }
        }
        // 番号の後の 1 ビットが違えば、同じインターフェイスではない。
        if !known {
            prop_assert!(answer.is_err());
        }
    }
}
