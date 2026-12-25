//! 引き方の語の、全ての値についての性質。

use super::measured;

/// 測った引き方は旗と住所の語が全て 0 で、家族は問わないか IPv4、種類は二つと「問わない」だけ。任意の八つの語。
#[kani::proof]
#[kani::unwind(1)]
fn ws2_resolve_hints() {
    let hints: [u32; 8] = kani::any();
    let [flags, family, kind, protocol, length, name, address, next] = hints;
    if measured(hints) {
        assert!(flags == 0 && length == 0 && name == 0 && address == 0 && next == 0 && kind <= 2);
        assert!((family == 0 && protocol == 0) || (family == 2 && kind == 1 && protocol == 6));
    } else {
        assert!(flags | family | kind | protocol | length | name | address | next != 0);
    }
}
