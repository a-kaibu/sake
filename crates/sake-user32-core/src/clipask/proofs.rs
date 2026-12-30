//! クリップボードの形式の名前の、任意の値についての証明。

/// 形式の名前は終わりの 0 と合わせて大きさに収まり、名前の先頭から取る。4 バイトまでの任意の名前と任意の大きさ。
#[kani::proof]
#[kani::unwind(6)]
fn clipboard_names_fit_the_buffer() {
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any_where(|len| *len <= 4);
    let room: usize = kani::any();
    match super::fitted_name(&name[..len], room) {
        Some(fitted) => {
            let (last, kept) = fitted.split_last().expect("終わりの 0");
            assert!(*last == 0 && fitted.len() <= room && (kept.len() == len || fitted.len() == room));
            assert!(name[..len].starts_with(kept));
        }
        None => assert!(room < 2),
    }
}
