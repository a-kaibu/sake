//! 縦断シナリオ: 多バイトの文字の種類 (`guest/mbcs.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/mbcs.golden`、1252 の設定で動かす) と同じ。既定の設定 (932) では始まりの
//! 多バイトのコードページは 932 (日本語版 Windows 実機、`guest/mbcs.ja-golden`)。

#[cfg(test)]
#[path = "common/defaults.rs"]
mod defaults;

#[cfg(test)]
mod mbcs {
    use sake_testkit::{MBCS, MBCS_EXIT};

    /// 既定の設定 (932) では日本語版 Windows 実機と同じく始まりから多バイトのコードページが 932 で、0x81 が先行
    /// バイト。_MB_CP_ANSI にしても 932。
    #[test]
    fn the_default_code_page_is_japanese() {
        let lines = ["start.same_as_acp=0x00000001", "start.lead.81=0x00000001", "get=0x000003a4 errno=0x00000000", "ansi.same_as_acp=0x00000001"];
        assert_eq!(super::defaults::default_settings_print(MBCS, MBCS_EXIT, &lines), Ok(()));
    }
}
