//! 言語の名前から、機械の表の言語を選ぶ。

use super::Tongue;

/// 地域の名前 `name` (英字は小文字) の言語。
///
/// # 契約
/// - 後: 言語か、中国語なら言語と字か地域までが、名前の終わりか `-` か `_` で終わるもの。`zh-hk_` は繁体字 @test(locale_names_choose_the_measured_tables)
#[must_use]
pub fn tongue(name: &[u16]) -> Tongue {
    const NAMES: [(&str, Tongue); 8] = [
        ("ja", Tongue::Japanese),
        ("ko", Tongue::Korean),
        ("zh-hans", Tongue::Simplified),
        ("zh-cn", Tongue::Simplified),
        ("zh-sg", Tongue::Simplified),
        ("zh-hant", Tongue::Traditional),
        ("zh-tw", Tongue::Traditional),
        ("zh-mo", Tongue::Traditional),
    ];
    let after = |prefix: &str| {
        let (head, rest) = name.split_at_checked(prefix.len())?;
        if !head.iter().copied().eq(prefix.encode_utf16()) {
            return None;
        }
        match rest.first() {
            None | Some(0x2D) => Some(false),
            Some(0x5F) => Some(true),
            Some(_) => None,
        }
    };
    if let Some(underscored) = after("zh-hk") {
        return if underscored { Tongue::Traditional } else { Tongue::HongKong };
    }
    for (prefix, tongue) in NAMES {
        if after(prefix).is_some() {
            return tongue;
        }
    }
    Tongue::Other
}
