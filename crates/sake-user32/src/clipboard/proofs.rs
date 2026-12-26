//! クリップボードの形式の名前の性質。状態の性質は `sake-user32-core`。

/// 形式の名前は終わりの 0 と合わせて大きさに収まり、名前の先頭から取る。4 バイトまでの任意の名前と任意の大きさ。
#[kani::proof]
#[kani::unwind(6)]
fn clipboard_names_fit_the_buffer() {
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any_where(|len| *len <= 4);
    let room: usize = kani::any();
    match super::fitted_name(&name[..len], room) {
        Some(fitted) => {
            assert!(fitted.len() < room && (fitted.len() == len || fitted.len() == room - 1));
            assert!(name[..len].starts_with(&fitted));
        }
        None => assert!(room < 2),
    }
}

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
