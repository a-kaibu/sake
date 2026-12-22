//! 規則 `guest-window-values`: ゲストは、当てずっぽうの数をウィンドウのハンドルとして渡さない。
//!
//! Windows はウィンドウのハンドルの下位の 16 ビットを表の番号として引くので、0x1234 のような小さい数は、測る機械で動いている
//! 他のプログラムのウィンドウに当たりうる (日本語版 Windows 実機で TranslateAcceleratorA に渡した 0x1234 が実在のウィンドウに当たり、
//! WM_COMMAND が届いた)。測りたいのが無効なハンドルなら、自分で作って壊したウィンドウのハンドルか、下位の 16 ビットが表の大きさを
//! 超える値 (0xFFF0 から 0xFFFE) を使う。0xFFFF は全ての最上段のウィンドウへ送る HWND_BROADCAST なので使わない。

use crate::{Repo, Report, Rule};

/// 数に続けて書くと、その数がウィンドウのハンドルになる形。
const CASTS: [&str; 2] = ["(HWND)(DWORD)", "(HWND)"];
/// ウィンドウの表の大きさを超える、下位の 16 ビット。
const BEYOND: core::ops::RangeInclusive<u32> = 0xFFF0..=0xFFFE;
/// Z 順の場所を表す値 (NULL か HWND_TOP と、HWND_BOTTOM)。
const PLACES: core::ops::RangeInclusive<u32> = 0..=1;

/// `text` の先頭の C の整数の値 (整数で始まらなければ `None`)。
fn literal(text: &str) -> Option<u32> {
    let (digits, radix) = text.strip_prefix("0x").map_or((text, 10), |rest| (rest, 16));
    let end = digits.find(|c: char| !c.is_digit(radix)).unwrap_or(digits.len());
    u32::from_str_radix(digits.get(..end)?, radix).ok()
}

/// 行の中の、当てずっぽうのウィンドウの値。
fn guessed(line: &str) -> bool {
    CASTS.iter().any(|cast| {
        line.match_indices(cast).any(|(at, _)| {
            let value = line.get(at.saturating_add(cast.len())..).and_then(|rest| literal(rest.trim_start()));
            value.is_some_and(|value| !PLACES.contains(&value) && !BEYOND.contains(&(value & 0xFFFF)))
        })
    })
}

/// ゲストの C に、当てずっぽうのウィンドウの値が無い。
pub(crate) fn guest_window_values(repo: &Repo, report: &mut Report) {
    for suffix in [".c", ".h"] {
        for (path, text) in repo.under("guest/", suffix) {
            for (at, line) in text.lines().enumerate() {
                if guessed(line) {
                    report.add(path, at.saturating_add(1), "数をウィンドウのハンドルとして渡している (他のプログラムのウィンドウに当たりうる): 作って壊したウィンドウか、下位の 16 ビットが 0xFFF0 から 0xFFFE の値を使う");
                }
            }
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-window-values",
    kind: crate::Kind::Structure,
    about: "ゲストは当てずっぽうの数をウィンドウのハンドルとして渡さない (測る機械の他のプログラムのウィンドウに当たる)。作って壊したウィンドウか、下位の 16 ビットが 0xFFF0 から 0xFFFE の値を使う",
    check: guest_window_values,
    breaks: &[
        |repo| repo.append("guest/accelkeys.c", "static HWND guess(void) { return (HWND)0x1234; }\n"),
        |repo| repo.append("guest/accelkeys.c", "static HWND guess(void) { return (HWND)(DWORD)0x00123456u; }\n"),
        |repo| repo.append("guest/accelkeys.c", "static HWND guess(void) { return (HWND)4660; }\n"),
        |repo| repo.append("guest/out.h", "static HWND everyone(void) { return (HWND)0xFFFFu; }\n"),
        |repo| repo.edit("guest/monitors.c", |text| text.replace("(HWND)0xFFF0u", "(HWND)0x1234")),
    ],
};
