//! 作る GUID の版と変種の Kani ハーネス。

/// 任意の通し番号の GUID は、版 4 と RFC 4122 の変種。
#[kani::proof]
#[kani::unwind(9)]
fn ole_guid_version() {
    let bytes = super::guid(kani::any());
    assert_eq!(bytes[7] >> 4, 4);
    assert_eq!(bytes[8] >> 6, 2);
}
