//! クリップボードの W 版の形式の名前の性質。状態の性質は `sake-user32-core`。

/// W 版の名前は全ての字が ASCII のときだけ、同じ字のバイトの名前になる。任意の 2 語。
#[kani::proof]
#[kani::unwind(4)]
fn clipboard_wide_names_are_ascii() {
    let units: [u16; 2] = kani::any();
    let name = sake::text::Wide::new(units.to_vec()).ascii();
    let ascii = units[0] < 0x80 && units[1] < 0x80;
    assert!(name.is_some() == ascii);
    if let Some(name) = name {
        assert!(name.len() == 2 && u16::from(name[0]) == units[0] && u16::from(name[1]) == units[1]);
    }
}
