//! 補助の設定の操作の番号と構造の大きさの証明。

/// 補助の設定の操作は 0x32 から 0x35 と 0x3A・0x3B だけで、偶数は読み、次の奇数は同じ種類を書く。構造の大きさは cbSize と語の数。
#[kani::proof]
#[kani::unwind(1)]
fn user_access_actions() {
    use super::{Access, AccessKeys, Sizes, action, fits, struct_size};
    let number: u32 = kani::any();
    let known = matches!(number, 0x32..=0x35 | 0x3A | 0x3B);
    match action(number) {
        None => assert!(!known),
        Some(Access::Get(kind)) => {
            assert!(known && number % 2 == 0);
            assert_eq!(action(number + 1), Some(Access::Set(kind)));
            assert_eq!(struct_size(kind) as usize, 4 + 4 * AccessKeys::default().words(kind).len());
            let (param, size) = (kani::any(), kani::any());
            assert_eq!(fits(kind, Sizes { param, size }), size == struct_size(kind) && (param == 0 || param == struct_size(kind)));
        }
        Some(Access::Set(_)) => assert!(known && number % 2 == 1),
    }
}
