//! DirectWrite のインターフェイスの IID と、オブジェクトが照会に答える面。IID は dwrite.h から dwrite_3.h の値。

use super::object::{Face, Kind};
use crate::win::ole32::com::{IID_IUNKNOWN, guid};

/// IDWriteFactory から IDWriteFactory7。
pub(super) const FACTORY: [[u8; 16]; 8] = [
    guid(0xB859_EE5A, 0xD838, 0x4B5B, [0xA2, 0xE8, 0x1A, 0xDC, 0x7D, 0x93, 0xDB, 0x48]),
    guid(0x3057_2F99, 0xDAC6, 0x41DB, [0xA1, 0x6E, 0x04, 0x86, 0x30, 0x7E, 0x60, 0x6A]),
    guid(0x0439_FC60, 0xCA44, 0x4994, [0x8D, 0xEE, 0x3A, 0x9A, 0xF7, 0xB7, 0x32, 0xEC]),
    guid(0x9A1B_41C3, 0xD3BB, 0x466A, [0x87, 0xFC, 0xFE, 0x67, 0x55, 0x6A, 0x3B, 0x65]),
    guid(0x4B0B_5BD3, 0x0797, 0x4549, [0x8A, 0xC5, 0xFE, 0x91, 0x5C, 0xC5, 0x38, 0x56]),
    guid(0x958D_B99A, 0xBE2A, 0x4F09, [0xAF, 0x7D, 0x65, 0x18, 0x98, 0x03, 0xD1, 0xD3]),
    guid(0xF374_4D80, 0x21F7, 0x42EB, [0xB3, 0x5D, 0x99, 0x5B, 0xC7, 0x2F, 0xC2, 0x23]),
    guid(0x35D0_E0B3, 0x9076, 0x4D2E, [0xA0, 0x16, 0xA9, 0x1B, 0x56, 0x8A, 0x06, 0xB4]),
];

/// IDWriteTextFormat から IDWriteTextFormat3。
pub(super) const TEXT_FORMAT: [[u8; 16]; 4] = [
    guid(0x9C90_6818, 0x31D7, 0x4FD3, [0xA1, 0x51, 0x7C, 0x5E, 0x22, 0x5D, 0xB5, 0x5A]),
    guid(0x5F17_4B49, 0x0D8B, 0x4CFB, [0x8B, 0xCA, 0xF1, 0xCC, 0xE9, 0xD0, 0x6C, 0x67]),
    guid(0xF67E_0EDD, 0x9E3D, 0x4ECC, [0x8C, 0x32, 0x41, 0x83, 0x25, 0x3D, 0xFE, 0x70]),
    guid(0x6D3B_5641, 0xE550, 0x430D, [0xA8, 0x5B, 0xB7, 0xBF, 0x48, 0xA9, 0x34, 0x27]),
];

/// IDWriteRenderingParams から IDWriteRenderingParams3。
pub(super) const RENDERING_PARAMS: [[u8; 16]; 4] = [
    guid(0x2F0D_A53A, 0x2ADD, 0x47CD, [0x82, 0xEE, 0xD9, 0xEC, 0x34, 0x68, 0x8E, 0x75]),
    guid(0x9441_3CF4, 0xA6FC, 0x4248, [0x8B, 0x50, 0x66, 0x74, 0x34, 0x8F, 0xCA, 0xD3]),
    guid(0xF9D7_11C3, 0x9777, 0x40AE, [0x87, 0xE8, 0x3E, 0x5A, 0xF9, 0xBF, 0x09, 0x48]),
    guid(0xB792_4BAA, 0x391B, 0x412A, [0x8C, 0x5C, 0xE4, 0x4C, 0xC2, 0xD8, 0x67, 0xDC]),
];

/// IDWriteNumberSubstitution。
pub(super) const NUMBER_SUBSTITUTION: [[u8; 16]; 1] = [
    guid(0x1488_5CC9, 0xBAB0, 0x4F90, [0xB6, 0xED, 0x5C, 0x36, 0x6A, 0x2C, 0xD0, 0x3D]),
];

/// `ids` のどれかか。
///
/// # 契約
/// - 後: `ids` に `wanted` があれば真 @kani(dwrite_factory_ids)
///
/// 篩型で絞らない: ID はどの並びでも (比べるだけ)
#[flux_rs::spec(fn(&[[u8; 16]], [u8; 16]) -> bool)]
fn listed(ids: &[[u8; 16]], wanted: [u8; 16]) -> bool {
    for id in ids {
        if *id == wanted {
            return true;
        }
    }
    false
}

/// 自分のインターフェイスが `ids` で、IUnknown を `unknown` の面で答えるオブジェクトの、照会に答える面。
///
/// # 契約
/// - 拒む: IUnknown と `ids` の他なら `None`
/// - 後: IUnknown は `unknown`、`ids` はどれも主な面 @kani(dwrite_factory_ids) @kani(dwrite_format_ids) @kani(dwrite_params_ids) @kani(dwrite_substitution_ids)
///
/// 篩型で絞らない: ID はどの並びでも (比べるだけ)
#[flux_rs::spec(fn(&[[u8; 16]], Face, [u8; 16]) -> Option<Face>)]
pub(super) fn face_in(ids: &[[u8; 16]], unknown: Face, wanted: [u8; 16]) -> Option<Face> {
    if wanted == IID_IUNKNOWN {
        Some(unknown)
    } else if listed(ids, wanted) {
        Some(Face::Main)
    } else {
        None
    }
}

/// 工場の照会に答える面。
///
/// # 契約
/// - 拒む: IUnknown と工場の IID の他なら `None`
/// - 後: IUnknown は自分だけの面、どの版の工場も同じ面 @kani(dwrite_factory_ids) @test(sake::guests dwfactory::the_default_host_matches_windows)
///
/// 篩型で絞らない: ID はどの並びでも (比べるだけ)
#[flux_rs::spec(fn([u8; 16]) -> Option<Face>)]
pub(super) fn factory_face(wanted: [u8; 16]) -> Option<Face> {
    face_in(&FACTORY, Face::Unknown, wanted)
}

/// オブジェクト `kind` の照会に答える面。
///
/// # 契約
/// - 拒む: IUnknown と自分のインターフェイスの IID の他なら `None`
/// - 後: 工場と形式の IUnknown は自分だけの面、描画の設定と数字の置き換えの IUnknown は主な面。自分のインターフェイスはどの版も主な面 @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows)
///
/// 篩型で絞らない: ID はどの並びでも (比べるだけ)
#[flux_rs::spec(fn(&Kind, [u8; 16]) -> Option<Face>)]
pub(super) fn face_of(kind: &Kind, wanted: [u8; 16]) -> Option<Face> {
    let (ids, unknown): (&[[u8; 16]], Face) = match kind {
        Kind::Factory { .. } => return factory_face(wanted),
        Kind::Format(_) => (&TEXT_FORMAT, Face::Unknown),
        Kind::Params(_) => (&RENDERING_PARAMS, Face::Main),
        Kind::Substitution => (&NUMBER_SUBSTITUTION, Face::Main),
    };
    face_in(ids, unknown, wanted)
}
