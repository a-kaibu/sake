//! `NSLog` と、`NSProcessInfo`・`NSBundle`。

use std::path::Path;

use sake_mac::end::End;

use crate::runs;
use crate::screen::build;

/// 行の日時と番号を除いた残り。
fn message(line: &str) -> (&str, &str) {
    let (time, rest) = line.split_at(23);
    assert!(time.bytes().zip("0000-00-00 00:00:00.000".bytes()).all(|(found, shape)| if shape == b'0' { found.is_ascii_digit() } else { found == shape }), "{time}");
    let (program, rest) = rest.split_once('[').unwrap();
    let (numbers, message) = rest.split_once("] ").unwrap();
    assert!(numbers.split(':').all(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())), "{numbers}");
    (program, message)
}

#[test]
fn logs_and_names_answer_as_recorded() {
    let (end, out, errors) = runs::execute_both(&build("log", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!(end, End::Exited(0));
    let lines: Vec<_> = String::from_utf8(errors).unwrap().lines().map(|line| {
        let (program, text) = message(line);
        format!("{program}|{text}")
    }).collect();
    assert_eq!(lines, [" a|MainMenu/File/New", " a|already", " a|two words 1 2 3 4 5 6"]);
    let expected = "process [a] same 1 1\nlocalized [About %@]\nlocalized value nil [New]\nlocalized value [Other]\n";
    assert_eq!(String::from_utf8(out).unwrap(), expected);
}

#[test]
fn menus_answer_as_recorded() {
    let (end, out, _) = runs::execute_both(&build("menus", false), b"/private/tmp/a", &[b"a"], &[]);
    assert_eq!(end, End::Exited(0), "{}", String::from_utf8_lossy(&out));
    let golden = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-mainmenu.stdout")).unwrap();
    // (`NSLog` の行を受けた所は、行の中の改行で `]` だけの行も持つ)
    let expected: String = golden.split_inclusive('\n').skip_while(|line| !line.starts_with("bundle ")).collect();
    assert_eq!(String::from_utf8(out).unwrap(), expected);
}
