//! 表示装置の列挙の証明。

/// 最初の表示の装置の説明は、どのコードページでも終わりにだけ 0 を持つ空でない文字列で、1252 では ASCII。全てのコードページ。
#[kani::proof]
#[kani::unwind(48)]
fn ddraw_primary_description() {
    let western: bool = kani::any();
    let page = if western { sake_kernel32_core::codepage::CodePage::Western } else { sake_kernel32_core::codepage::CodePage::Japanese };
    let text = crate::drivers::primary_description(page);
    let at: usize = kani::any();
    kani::assume(at < text.len());
    assert!(text.len() > 1);
    assert_eq!(text[at] == 0, at + 1 == text.len());
    assert!(!western || text[at].is_ascii());
}

/// 装置を指す GUID は二つだけ: 列挙が渡す GUID (guest/ddenumex.golden の guid の四つの語) と全て 0。どのビットを変えても指さなくなる。
#[kani::proof]
#[kani::unwind(17)]
fn ddraw_two_guids_name_the_display() {
    let words: [u32; 4] = kani::any();
    let [first, second, third, fourth] = words.map(u32::to_le_bytes);
    let mut guid = [0; 16];
    guid[..4].copy_from_slice(&first);
    guid[4..8].copy_from_slice(&second);
    guid[8..12].copy_from_slice(&third);
    guid[12..].copy_from_slice(&fourth);
    let listed = words == [0x6768_5559, 0x11d0_3106, 0xaa00_71b9, 0x9f2f_3400];
    assert_eq!(crate::drivers::names_display(&guid), listed || words == [0; 4]);
}

/// DirectDrawEnumerateExA の旗: 三つの旗だけを受け、モニターに付いた装置を渡すかは DDENUM_ATTACHEDSECONDARYDEVICES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_enumerate_flags() {
    let flags: u32 = kani::any();
    assert_eq!(crate::drivers::lists_attached(flags), if flags < 8 { Some(flags & 1 != 0) } else { None });
}
