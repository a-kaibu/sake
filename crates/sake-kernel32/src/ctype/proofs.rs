//! LCMapStringEx の地域の名前 (`measured_locale_name`) の性質: ASCII の大文字と小文字を区別せず、測った名前だけを
//! 受ける。写しそのものと Windows 実機との照合は guest/lcmapex.c の縦断試験。

use super::measured_locale_name;

/// 範囲: LCMapStringEx の地域の名前は ASCII の大文字と小文字を区別せず測った名前だけ。
#[kani::proof]
#[kani::unwind(23)]
fn lcmapex_measured_names() {
    let name: [u8; 5] = kani::any();
    let flipped = name.map(|byte| if byte.is_ascii_alphabetic() { byte ^ 0x20 } else { byte });
    // 大文字と小文字を入れ替えても答えは同じ。
    assert_eq!(measured_locale_name(&name), measured_locale_name(&flipped));
    // 5 文字の名前で受けるのは en-US・ja-JP・xx-ZZ (の大文字と小文字の違い) だけ。
    let known = [*b"en-US", *b"ja-JP", *b"xx-ZZ"];
    assert_eq!(measured_locale_name(&name), known.iter().any(|known| known.eq_ignore_ascii_case(&name)));
    assert!(measured_locale_name(b""));
    assert!(measured_locale_name(b"!X-SYS-DEFAULT-LOCALE"));
    // 中立の名前で測ったのは ja と en だけ (guest/lcmapex.golden の ex.ja・ex.en)。
    assert!(measured_locale_name(b"ja") && measured_locale_name(b"EN"));
    assert!(!measured_locale_name(b"fr") && !measured_locale_name(b"j"));
}
