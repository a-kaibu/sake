//! 規則 `printf-letters`: wsprintfA・wsprintfW が読む書式の文字は、Windows 実機で測った行がある。
//!
//! 測っていない書式を読んだつもりで黙って違う文字を書くと、ゲストは止まらずに違う答えで進む。体験版 0b71 は `%.8x` (整数の精度)
//! で止まり、測るとそれまでの読み方では大きさ (`h`・`l`) と印の扱いも実機と違っていた。書式の文字を足すときは、先に実機で測る。
//!
//! crates/sake/src/win/user32/printf.rs の `fn size` (大きさ) と `fn piece` (種類) が比べる英字のそれぞれについて、
//! guest/printfint.golden か guest/printfend.golden に、その種類の行 (`grid.x `・`.%s `・`.%p|`) と、その大きさの整数・文字列・文字の行
//! (`.%hd `・`.%hs `・`.%hc `) があることを見る。

use crate::{Repo, Report, Rule};

/// 書式を読む実装。
const SOURCE: &str = "crates/sake/src/win/user32/printf.rs";
/// 書式ごとの行を持つ、実機の答え。
const GOLDENS: [&str; 2] = ["guest/printfint.golden", "guest/printfend.golden"];
/// 大きさごとに測る種類。
const SIZED: [char; 3] = ['d', 's', 'c'];

/// `text` の関数 `name` が比べる英字 (`b'x'`) と、その行 (1 から)。
fn letters(text: &str, name: &str) -> Vec<(usize, char)> {
    let head = format!("fn {name}(");
    let body = text.lines().enumerate().skip_while(|(_, line)| !line.starts_with(&head)).take_while(|(_, line)| *line != "}");
    let mut found = Vec::new();
    for (at, line) in body {
        for quoted in line.split("b'").skip(1) {
            let mut rest = quoted.chars();
            if let (Some(letter), Some('\'')) = (rest.next(), rest.next())
                && letter.is_ascii_alphabetic()
            {
                found.push((at.saturating_add(1), letter));
            }
        }
    }
    found
}

/// 書式の文字に、実機で測った行がある。
fn printf_letters(repo: &Repo, report: &mut Report) {
    let text = repo.text(SOURCE);
    let heads = |format: &str| [format!("grid.{format} "), format!(".%{format} "), format!(".%{format}|")];
    let measured = |format: &str| heads(format).iter().any(|head| GOLDENS.iter().any(|golden| repo.text(golden).lines().any(|line| line.contains(head))));
    let (sizes, kinds) = (letters(text, "size"), letters(text, "piece"));
    if sizes.is_empty() || kinds.is_empty() {
        report.add(SOURCE, 1, "大きさを読む fn size と種類を読む fn piece の英字が見つからない (この規則が読む形で書く)");
    }
    for (line, kind) in kinds {
        if !measured(&kind.to_string()) {
            report.add(SOURCE, line, format!("書式 %{kind} を Windows 実機で測った行が guest/printfint.golden と guest/printfend.golden に無い: 先に測る"));
        }
    }
    for (line, size) in sizes {
        for kind in SIZED {
            if !measured(&format!("{size}{kind}")) {
                report.add(SOURCE, line, format!("書式 %{size}{kind} を Windows 実機で測った行が guest/printfint.golden と guest/printfend.golden に無い: 先に測る"));
            }
        }
    }
}

/// 規則 printf-letters と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "printf-letters",
    kind: crate::Kind::Structure,
    about: "wsprintfA・wsprintfW が読む書式の文字 (種類と大きさ) は、Windows 実機で測った行が guest/printfint.golden か guest/printfend.golden にある",
    check: printf_letters,
    breaks: &[
        |repo| repo.edit(SOURCE, |text| text.replacen("Some(b'd' | b'i')", "Some(b'd' | b'i' | b'o')", 1)),
        |repo| repo.edit(SOURCE, |text| text.replacen("Some(b'l' | b'w')", "Some(b'l' | b'w' | b'q')", 1)),
        |repo| repo.edit(SOURCE, |text| text.replacen("fn piece(", "fn one_piece(", 1)),
        |repo| repo.edit("guest/printfend.golden", |text| text.replace(".%tc ", ".%hc ")),
    ],
};
