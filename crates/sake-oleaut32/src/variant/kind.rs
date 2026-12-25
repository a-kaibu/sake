//! VARIANT の種類 (VARTYPE) の分け方。

use crate::answer::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH};

#[cfg(kani)]
mod proofs;

/// 配列の旗。
pub(super) const ARRAY: u16 = 0x2000;
/// 参照の旗。
pub(super) const BYREF: u16 = 0x4000;
/// どの種類にも立たない旗 (VT_VECTOR と VT_RESERVED)。
const NEVER: u16 = 0x9000;
/// 旗を除いた種類のビット。
const BASE: u16 = 0x0FFF;
pub(super) use sake_variant::DECIMAL;
/// VT_RECORD。
const RECORD: u16 = 0x24;
/// VT_DISPATCH。
const DISPATCH: u16 = 9;
/// VT_ERROR。
const ERROR: u16 = 0xA;
/// VT_INT。
const INT: u16 = 0x16;
/// VT_CLSID。
const CLASS_ID: u16 = 0x48;

/// VARIANT の中身の持ち方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    /// 放すものの無い値か参照。
    Plain,
    /// BSTR。
    Text,
    /// オブジェクト。
    Object,
    /// SAFEARRAY。
    Array,
    /// レコード。
    Record,
}

/// 種類 `kind` の中身の持ち方。
///
/// # 契約
/// - 拒む: VARIANT の種類でなければ `None`。配列と参照の旗は VT_EMPTY と VT_NULL に付かない
/// - 後: 参照は何でも `Plain`、参照でない配列は `Array`、他は旗の無い種類の持ち方 @kani(oleaut_variant_clearing) @test(sake::guests varhold::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
pub(super) const fn held(kind: u16) -> Option<Held> {
    if kind & NEVER != 0 {
        return None;
    }
    let base = match kind & BASE {
        0 | 1 if kind & (ARRAY | BYREF) != 0 => return None,
        0..=7 | 0xA..=0xC | DECIMAL | 0x10..=0x17 => Held::Plain,
        8 => Held::Text,
        9 | 0xD => Held::Object,
        0x24 => Held::Record,
        _ => return None,
    };
    Some(if kind & BYREF != 0 {
        Held::Plain
    } else if kind & ARRAY != 0 {
        Held::Array
    } else {
        base
    })
}

/// 種類 `kind` が、Windows の VariantClear の落ちる VT_CLSID か。
///
/// # 契約
/// - 後: 旗を除いて VT_CLSID なら真 @kani(oleaut_variant_clearing)
///
/// 篩型で絞らない: 種類はどの値でも (ビットを見るだけ)
pub(super) const fn class_id(kind: u16) -> bool {
    kind & BASE == CLASS_ID
}

/// VarCmp の、比べられない種類の組の断り方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// DISP_E_TYPEMISMATCH。
    Mismatch,
    /// DISP_E_BADVARTYPE。
    BadKind,
}

impl Refusal {
    /// 断る HRESULT。
    ///
    /// # 契約
    /// - 後: 名前の通り @test(sake::guests varcmpkind::the_default_host_matches_windows)
    pub(super) const fn hresult(self) -> u32 {
        match self {
            Self::Mismatch => DISP_E_TYPEMISMATCH,
            Self::BadKind => DISP_E_BADVARTYPE,
        }
    }
}

/// VarCmp の、種類の組の比べ方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Together {
    /// 数・文字列・VT_EMPTY・VT_NULL の組。
    Values,
    /// VT_ERROR どうし (符号の付いた 32 ビットの順)。
    Codes,
    /// 比べられない。
    Refused(Refusal),
}

/// 一番上のビットを除いた種類 `left` と `right` の、VarCmp の比べ方。
///
/// # 契約
/// - 後: 配列とレコードの組、VT_DISPATCH か VT_ERROR と他の種類の組は `Mismatch`、VarCmp の知らない種類が在れば `BadKind`。VT_INT は左だけで比べられる @kani(oleaut_compare_kinds) @test(sake::guests varcmpkind::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
pub(super) const fn together(left: u16, right: u16) -> Together {
    const fn owning(kind: u16) -> bool {
        kind & ARRAY != 0 || kind == RECORD
    }
    const fn known(kind: u16) -> bool {
        matches!(kind, 0..=0xB | DECIMAL | 0x11 | 0x14)
    }
    let refusal = if owning(right) {
        Refusal::Mismatch
    } else if owning(left) {
        if matches!(right, 0..=0x11 | 0x14) { Refusal::Mismatch } else { Refusal::BadKind }
    } else if !known(right) || !(known(left) || left == INT) {
        Refusal::BadKind
    } else {
        match (left, right) {
            (ERROR, ERROR) => return Together::Codes,
            (DISPATCH | ERROR, _) | (_, DISPATCH | ERROR) => Refusal::Mismatch,
            _ => return Together::Values,
        }
    };
    Together::Refused(refusal)
}

/// 参照の先の値の持ち方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// 放すものの無い、このバイトの数の値。
    Bytes(u32),
    /// 16 バイトの DECIMAL (先頭の語は VARIANT の種類と重なる)。
    Decimal,
    /// BSTR。
    Text,
    /// オブジェクト。
    Object,
    /// SAFEARRAY。
    Array,
    /// 別の VARIANT。
    Variant,
    /// レコード。
    Record,
}

/// 参照 `kind` の先の値の持ち方。
///
/// # 契約
/// - 拒む: 参照の先になれない種類なら `None`。配列の旗が在れば、他のどのビットも見ない
/// - 後: 値のバイトの数は 1・2・4・8 のどれか @kani(variant_targets) @test(sake::guests varhold::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
pub(super) const fn target(kind: u16) -> Option<Target> {
    if kind & ARRAY != 0 {
        return Some(Target::Array);
    }
    Some(match kind & !BYREF {
        0x10 | 0x11 => Target::Bytes(1),
        2 | 0xB | 0x12 => Target::Bytes(2),
        3 | 4 | 0xA | 0x13 | 0x16 | 0x17 => Target::Bytes(4),
        5..=7 | 0x14 | 0x15 => Target::Bytes(8),
        DECIMAL => Target::Decimal,
        8 => Target::Text,
        9 | 0xD => Target::Object,
        0xC => Target::Variant,
        0x24 => Target::Record,
        _ => return None,
    })
}
