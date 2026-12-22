//! 縦断シナリオ: プロセスの名前とコマンド行 (`guest/process.c`)。GetCommandLineA の指し先と中身、
//! GetModuleFileNameA の長さ・切り詰め・エラー。名前 `process.exe` で動かし、偽のホストの様々な
//! 振る舞いの下で、標準出力と終了コードが Windows 実機 (`guest/process.golden`) と同じ。名前と
//! 引数の型が、使えない文字を拒む。

#[cfg(test)]
mod process {
    use proptest::prelude::*;
    use sake::run::{Arguments, ExeName, Program, join_arguments};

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
                let mut slashes = 0;
                while rest.next_if_eq(&'\\').is_some() {
                    slashes += 1;
                }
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
    }
}
