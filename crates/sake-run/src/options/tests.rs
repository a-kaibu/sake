//! 実行するものの名前と引数、画面の大きさの名前の性質。

use proptest::prelude::*;
use sake_geom::Size;

use super::{Arguments, ExeName, Program, Screen, Speakers, join_arguments};

#[test]
fn the_command_line_quotes_the_path_and_appends_the_arguments() {
    let name = ExeName::new("game.exe").expect("名前");
    let program = Program::exe(&[]).named(name);
    assert_eq!(program.command_line(), "\"C:\\game.exe\"");
    let arguments = Arguments::new("-a \"b c\"").expect("引数");
    assert_eq!(program.with_arguments(arguments).command_line(), "\"C:\\game.exe\" -a \"b c\"");
}

/// msvcrt の argv の分け方 (guest/crt/msvcrt/startup.c の split の、実行ファイルの名前の後)。
fn split(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = line.trim_start_matches([' ', '\t']).chars().peekable();
    while rest.peek().is_some() {
        let (mut word, mut quoted) = (String::new(), false);
        loop {
            let slashes = std::iter::from_fn(|| rest.next_if_eq(&'\\')).count();
            if rest.peek() == Some(&'"') {
                word.extend(std::iter::repeat_n('\\', slashes / 2));
                if slashes % 2 == 1 {
                    word.push('"');
                    rest.next();
                } else {
                    rest.next();
                    if quoted && rest.next_if_eq(&'"').is_some() {
                        word.push('"');
                    }
                    quoted = !quoted;
                }
                continue;
            }
            word.extend(std::iter::repeat_n('\\', slashes));
            match rest.next() {
                Some(' ' | '\t') if !quoted => break,
                Some(ch) => word.push(ch),
                None => break,
            }
        }
        found.push(word);
        while rest.next_if(|&ch| ch == ' ' || ch == '\t').is_some() {}
    }
    found
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

    /// 名前は、表示できる ASCII でパスの区切りなどを含まない空でない文字だけを受け付ける。
    #[test]
    fn names_take_only_plain_file_names(text in "\\PC{0,12}") {
        let plain = !text.is_empty() && text.chars().all(|c| !c.is_ascii_control() && !"\\/:*?\"<>|".contains(c));
        prop_assert_eq!(ExeName::new(&text).is_some(), plain);
        let arguments = text.bytes().all(|b| b == b'\t' || !b.is_ascii_control());
        prop_assert_eq!(Arguments::new(&text).is_some(), arguments);
    }

    /// 引数の列を並べた行を、msvcrt の分け方で分けると元の列に戻る。
    #[test]
    fn joined_arguments_split_back_into_the_same_list(list in proptest::collection::vec("[a \t\"\\\\あ]{0,8}", 0..5)) {
        prop_assert_eq!(split(&join_arguments(&list)), list);
    }

    /// 画面の大きさと音の装置は、記録の形の名前から戻る。知らない名前と測っていない大きさは無い。
    #[test]
    fn names_and_sizes_go_back(at in 0..Screen::ALL.len(), text in "[0-9a-z]{0,8}", width in 0u32..2000, height in 0u32..1500) {
        let screen = Screen::ALL[at];
        prop_assert_eq!(Screen::from_name(screen.name()), Some(screen));
        prop_assert_eq!(Screen::from_name(&text).map(Screen::name), Screen::ALL.iter().map(|screen| screen.name()).find(|name| *name == text));
        let Size { width: x, height: y } = screen.size();
        prop_assert_eq!(Screen::sized(Size { width: x.cast_unsigned(), height: y.cast_unsigned() }), Some(screen));
        let odd = Size { width, height };
        let signed = Size { width: width.cast_signed(), height: height.cast_signed() };
        prop_assert!(Screen::sized(odd).is_none_or(|screen| screen.size() == signed));
        for speakers in [Speakers::Virtual, Speakers::None] {
            prop_assert_eq!(Speakers::from_name(speakers.name()), Some(speakers));
        }
        prop_assert_eq!(Speakers::from_name(&format!("{text}.")), None);
    }

    /// コマンド行は、囲んだ実行ファイルの道筋に引数を続けたもの。
    #[test]
    fn a_command_line_starts_with_the_quoted_path(name in "[a-zあ]{1,8}", text in "[a-z \t\"]{0,8}") {
        let (Some(name), Some(arguments)) = (ExeName::new(&name), Arguments::new(&text)) else { return Err(TestCaseError::fail("名前か引数")) };
        let line = Program::exe(&[]).named(name).with_arguments(arguments).command_line();
        let quoted = format!("\"C:\\{}\"", name.get());
        let after = if text.is_empty() { String::new() } else { format!(" {text}") };
        prop_assert_eq!(line, format!("{quoted}{after}"));
    }
}
