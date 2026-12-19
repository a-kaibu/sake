//! 縦断シナリオ: 実行時のエラーで終わること (_amsg_exit、`guest/amsgexit.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが
//! Windows 実機 (`guest/amsgexit.golden`) と同じ。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod amsgexit {
    use sake_host_fake::Behavior;
    use sake_testkit::{AMSGEXIT, AMSGEXIT_EXIT, AMSGEXIT_GOLDEN};

    /// 標準エラーを空と見なす比べ方では一致しない (標準エラーの比べ方が効いている)。
    #[test]
    fn the_stderr_is_compared() {
        let empty = super::scenario::matches_windows(AMSGEXIT, AMSGEXIT_GOLDEN, AMSGEXIT_EXIT, Behavior::default());
        assert!(empty.is_err_and(|why| why.starts_with("標準エラーが違う")));
    }

}
