//! 縦断シナリオ: プロセスの名前とコマンド行 (`guest/process.c`)。GetCommandLineA の指し先と中身、
//! GetModuleFileNameA の長さ・切り詰め・エラー。名前 `process.exe` で動かし、偽のホストの様々な
//! 振る舞いの下で、標準出力と終了コードが Windows 実機 (`guest/process.golden`) と同じ。名前と
//! 引数の型が、使えない文字を拒む。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod process {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake::run::{Arguments, ExeName, Program};
    use sake_testkit::{PROCESS, PROCESS_EXIT, PROCESS_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        let name = ExeName::new("process.exe").ok_or("名前")?;
        super::scenario::matches_windows(Program::exe(PROCESS).named(name), PROCESS_GOLDEN, PROCESS_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    #[test]
    fn the_command_line_quotes_the_path_and_appends_the_arguments() {
        let name = ExeName::new("game.exe").expect("名前");
        let program = Program::exe(&[]).named(name);
        assert_eq!(program.command_line(), "\"C:\\game.exe\"");
        let arguments = Arguments::new("-a \"b c\"").expect("引数");
        assert_eq!(program.with_arguments(arguments).command_line(), "\"C:\\game.exe\" -a \"b c\"");
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、名前とコマンド行は同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }

        /// 名前は、表示できる ASCII でパスの区切りなどを含まない空でない文字だけを受け付ける。
        #[test]
        fn names_take_only_plain_file_names(text in "\\PC{0,12}") {
            let plain = !text.is_empty() && text.bytes().all(|b| (0x20..=0x7E).contains(&b) && !b"\\/:*?\"<>|".contains(&b));
            prop_assert_eq!(ExeName::new(&text).is_some(), plain);
            let arguments = text.bytes().all(|b| b == b'\t' || (0x20..=0x7E).contains(&b));
            prop_assert_eq!(Arguments::new(&text).is_some(), arguments);
        }
    }
}
