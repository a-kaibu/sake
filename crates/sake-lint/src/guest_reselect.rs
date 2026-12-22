//! 規則 `guest-reselect`: 選んである画像か色空間を選び直すゲストは、そのハンドルを `LOW_HANDLE` (guest/lowhandle.h) で作る。
//!
//! 32 ビットのプログラムの画像と色空間のハンドルは半分の割合で最上位のビットが立ち、立つハンドルは選び直したときの動きが違う
//! (docs/measured/gdi32.md)。普通に作ると、実機の答えが回によって変わる (brushorg と colorsp が CI の Windows でときどき落ちた)。

use crate::{Repo, Report, Rule};

/// 選び直しの呼び出し。
const SELECTS: [&str; 2] = ["SelectObject(", "SetColorSpace("];

/// 低いハンドルを作る形。
const LOW: &str = "LOW_HANDLE(";

/// 名前の文字か。
const fn wordy(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// 行 `line` が変数 `name` に入れ直すか (`name = ..`)。
fn assigns(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(at, _)| {
        let before = line.get(..at).and_then(|text| text.bytes().last());
        let after = at.checked_add(name.len()).and_then(|end| line.get(end..)).unwrap_or("");
        !before.is_some_and(wordy) && after.starts_with(" = ")
    })
}

/// 変数 `name` が、ゲストの作った画像を持つか (`HBITMAP` で宣言し、SelectObject の答えの前の画像ではない)。
fn bitmap(text: &str, name: &str) -> bool {
    !text.lines().any(|line| assigns(line, name) && line.contains(SELECTS[0])) && text.lines().filter_map(|line| line.split_once("HBITMAP ")).any(|(_, rest)| rest.split(|byte: char| !byte.is_ascii_alphanumeric() && byte != '_').any(|word| word == name))
}

/// 行の中の呼び出し `select` の、二つの変数の引数 `(dc, object)`。
fn arguments<'a>(line: &'a str, select: &str) -> Vec<(&'a str, &'a str)> {
    let mut found = Vec::new();
    for (_, rest) in line.match_indices(select).filter_map(|(at, _)| line.split_at_checked(at.saturating_add(select.len()))) {
        let Some((given, _)) = rest.split_once(')') else { continue };
        if let Some((dc, object)) = given.split_once(", ") && dc.bytes().chain(object.bytes()).all(wordy) {
            found.push((dc, object));
        }
    }
    found
}

/// 選んであるものを選び直す行の番号 (0 始まり)。
fn reselected(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut chosen: Vec<(&str, &str, &str)> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if line.starts_with('}') {
            chosen.clear();
        }
        for select in SELECTS {
            for (dc, object) in arguments(line, select) {
                let watched = select == "SetColorSpace(" || bitmap(text, object);
                if watched && chosen.contains(&(select, dc, object)) {
                    found.push(at);
                }
                chosen.retain(|(kept, on, _)| *kept != select || *on != dc);
                chosen.push((select, dc, object));
            }
        }
        chosen.retain(|(_, dc, object)| !assigns(line, dc) && !assigns(line, object));
    }
    found
}

/// 選び直すゲストは低いハンドルを作る。
pub(crate) fn guest_reselect(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".c") {
        if text.contains(LOW) {
            continue;
        }
        for at in reselected(text) {
            report.add(path, at.saturating_add(1), "選んである画像か色空間を選び直している (最上位のビットの立つハンドルは答えが違い、実機の答えが回によって変わる): ハンドルを guest/lowhandle.h の LOW_HANDLE で作る");
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-reselect",
    kind: crate::Kind::Structure,
    about: "DC に選んである画像か色空間を選び直すゲストは、ハンドルを guest/lowhandle.h の LOW_HANDLE (最上位のビットの立たないハンドル) で作る",
    check: guest_reselect,
    breaks: &[
        |repo| repo.edit("guest/brushorg.c", |text| text.replace(LOW, "HIGH_HANDLE(")),
        |repo| repo.edit("guest/colorsp.c", |text| text.replace(LOW, "HIGH_HANDLE(")),
    ],
};

#[cfg(test)]
mod tests {
    use super::reselected;

    #[test]
    fn only_a_second_selection_of_the_same_bitmap_is_found() {
        let twice = "void entry(void) {\n    HBITMAP first, second;\n    SelectObject(dc, first);\n    SelectObject(dc, first);\n}\n";
        assert_eq!(reselected(twice), [3]);
        // 別の画像、作り直した画像、別の DC、別の関数、ブラシ。
        assert!(reselected(&twice.replacen("SelectObject(dc, first)", "SelectObject(dc, second)", 1)).is_empty());
        assert!(reselected(&twice.replacen("first);\n", "first);\n    first = made();\n", 1)).is_empty());
        assert!(reselected(&twice.replacen("SelectObject(dc,", "SelectObject(other,", 1)).is_empty());
        assert!(reselected(&twice.replacen("first);\n", "first);\n}\nvoid next(void) {\n", 1)).is_empty());
        assert!(reselected(&twice.replace("HBITMAP", "HBRUSH")).is_empty());
        // 選ぶ前に選んであった画像 (標準のもの) へ戻す。
        assert!(reselected(&twice.replacen("second;\n", "second;\n    first = (HBITMAP)SelectObject(dc, second);\n", 1)).is_empty());
        // 間に他の物を選ぶ。
        assert!(reselected(&twice.replacen("first);\n", "first);\n    SelectObject(dc, second);\n", 1)).is_empty());
        assert_eq!(reselected("    SetColorSpace(dc, space);\n    old = SetColorSpace(dc, space);\n"), [1]);
    }
}
