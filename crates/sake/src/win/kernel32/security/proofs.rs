//! セキュリティ属性の記述子の欄の番地と NULL の記述子の見分け方の、全ての入力についての性質。

/// CreateDirectoryA・W のセキュリティ属性: NULL は読まず、他は番地 + 4 の記述子の欄を読み、全て 0 のバイトだけを NULL の記述子とする。
#[kani::proof]
#[kani::unwind(1)]
fn directory_security_fields() {
    let security: u32 = kani::any();
    match super::descriptor_field(security) {
        None => assert_eq!(security, 0),
        Some(field) => {
            assert_ne!(security, 0);
            assert_eq!(field, security.wrapping_add(4));
        }
    }
    let bytes: [u8; 4] = kani::any();
    assert_eq!(super::plain_descriptor(bytes), bytes[0] == 0 && bytes[1] == 0 && bytes[2] == 0 && bytes[3] == 0);
}
