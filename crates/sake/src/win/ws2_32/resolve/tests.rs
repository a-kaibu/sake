//! よその機械の名前の見分け方。

use super::elsewhere;

/// 点でつないだ名前だけがよその機械で、数の住所とこの機械の名前は違う。
#[test]
fn only_names_of_other_machines_are_elsewhere() {
    for name in ["config.example.invalid", "a.b", "x-1.example.com", "127.0.0.1.example"] {
        assert!(elsewhere(name.as_bytes()), "{name}");
    }
    for name in ["", "localhost", "my.LocalHost", "machine", "127.0.0.1", "1.2", "::1", "a..b", ".a", "a.", "a b.c", "%1.c"] {
        assert!(!elsewhere(name.as_bytes()), "{name}");
    }
}
