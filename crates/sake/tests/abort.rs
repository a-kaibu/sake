//! 縦断シナリオ: 異常な終わり (abort、`guest/abort.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが
//! Windows 実機 (`guest/abort.golden`) と同じ。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod abort {
    use sake_host_fake::Behavior;
    use sake_testkit::{ABORT, ABORT_EXIT, ABORT_GOLDEN, ABORT_STDERR};

    /// 標準エラーに文を書く msvcrt (VC の abort の _RT_ABORT) とは一致しない (Windows の msvcrt は書かない)。
    #[test]
    fn the_stderr_is_compared() {
        assert!(ABORT_STDERR.is_empty());
        assert_eq!(super::scenario::matches_windows(ABORT, ABORT_GOLDEN, ABORT_EXIT, Behavior::default()), Ok(()));
        let written = super::scenario::matches_windows_with_stderr(ABORT, ABORT_GOLDEN, b"\r\nabnormal program termination\r\n", ABORT_EXIT, Behavior::default());
        assert!(written.is_err_and(|why| why.starts_with("標準エラーが違う")));
    }
}
