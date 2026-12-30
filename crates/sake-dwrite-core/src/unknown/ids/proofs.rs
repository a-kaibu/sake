//! DirectWrite の IID と面の規則。

use super::*;

/// 任意の IID のうち、IUnknown と `ids` だけに面があり、IUnknown は `unknown`、`ids` は主な面。
fn answers_only(ids: &[[u8; 16]], unknown: Face) {
    let wanted: [u8; 16] = kani::any();
    let mut own = false;
    for id in ids {
        own |= u128::from_le_bytes(*id) == u128::from_le_bytes(wanted);
    }
    let expected = if u128::from_le_bytes(wanted) == u128::from_le_bytes(IID_IUNKNOWN) { Some(unknown) } else { own.then_some(Face::Main) };
    assert_eq!(face_in(ids, unknown, wanted), expected);
}

/// 工場は、IUnknown が別の面で、dwrite.h の八つの工場が主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_factory_ids() {
    answers_only(&FACTORY, Face::Unknown);
}

/// 形式は、IUnknown が別の面で、四つの版が主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_format_ids() {
    answers_only(&TEXT_FORMAT, Face::Unknown);
}

/// 描画の設定は、IUnknown も四つの版も主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_params_ids() {
    answers_only(&RENDERING_PARAMS, Face::Main);
}

/// 数字の置き換えは、IUnknown も自分のインターフェイスも主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_substitution_ids() {
    answers_only(&NUMBER_SUBSTITUTION, Face::Main);
}

/// 任意の IID が `ids` にあるか。
fn among(ids: &[[u8; 16]], wanted: [u8; 16]) -> bool {
    let mut found = false;
    for id in ids {
        found |= u128::from_le_bytes(*id) == u128::from_le_bytes(wanted);
    }
    found
}

/// 家族は、一覧の版が一覧の面、家族の版が主な面、IUnknown が別の面で、他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_family_ids() {
    let wanted: [u8; 16] = kani::any();
    let expected = if among(&FONT_LIST, wanted) {
        Some(Face::List)
    } else if among(&FONT_FAMILY, wanted) {
        Some(Face::Main)
    } else {
        among(&[IID_IUNKNOWN], wanted).then_some(Face::Unknown)
    };
    assert_eq!(family_face(wanted), expected);
}

/// レイアウトは、形式の版が形式の面、レイアウトの版が主な面、IUnknown が別の面で、他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_layout_ids() {
    let wanted: [u8; 16] = kani::any();
    let expected = if among(&TEXT_FORMAT, wanted) {
        Some(Face::Format)
    } else if among(&TEXT_LAYOUT, wanted) {
        Some(Face::Main)
    } else {
        among(&[IID_IUNKNOWN], wanted).then_some(Face::Unknown)
    };
    assert_eq!(layout_face(wanted), expected);
}

/// 代わりの書体の決まりは、IUnknown が別の面で、二つの版が主な面。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_fallback_ids() {
    answers_only(&FONT_FALLBACK, Face::Unknown);
}

/// 書体の実体は、参照の版が参照の面、実体の版と IUnknown が主な面で、他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_face_ids() {
    let wanted: [u8; 16] = kani::any();
    let expected = if among(&FONT_FACE_REFERENCE, wanted) {
        Some(Face::Reference)
    } else {
        (among(&FONT_FACE, wanted) || among(&[IID_IUNKNOWN], wanted)).then_some(Face::Main)
    };
    assert_eq!(font_face_face(wanted), expected);
}

/// 集まり・書体・ファイルは IUnknown が主な面、読み手・文字列は自分だけの面で、自分のどの版も主な面。他には答えない。
#[kani::proof]
#[kani::unwind(17)]
fn dwrite_single_ids() {
    let wanted: [u8; 16] = kani::any();
    let kinds: [(&[[u8; 16]], Face); 5] = [(&FONT_COLLECTION, Face::Main), (&FONT, Face::Main), (&FONT_FILE, Face::Main), (&FONT_FILE_LOADER, Face::Unknown), (&LOCALIZED_STRINGS, Face::Unknown)];
    for (ids, unknown) in kinds {
        let expected = if among(&[IID_IUNKNOWN], wanted) { Some(unknown) } else { among(ids, wanted).then_some(Face::Main) };
        assert_eq!(face_in(ids, unknown, wanted), expected);
    }
}
