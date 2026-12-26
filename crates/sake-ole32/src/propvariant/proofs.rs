//! PROPVARIANT の型ごとの持つブロック。

use super::owned;

/// 持つブロックは初めの語・二番目の語・無し (0) のどれかで、文字列と CLSID は初めの語、塊は二番目の語。任意の型と語。
#[kani::proof]
#[kani::unwind(1)]
fn prop_variant_owned() {
    let (kind, low, high): (u16, u32, u32) = kani::any();
    let block = owned(kind, low, high);
    let first = kind == 30 || kind == 31 || kind == 72;
    match block {
        Some(block) if first => assert!(block == low),
        Some(block) if kind == 65 => assert!(block == high),
        Some(block) => assert!(block == 0 && !first && kind != 65 && kind <= 64),
        None => assert!(!first && kind != 65 && kind != 0),
    }
}
