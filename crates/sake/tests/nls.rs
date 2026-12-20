//! 縦断シナリオ: 地域の情報 (`guest/nls.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/nls.golden`、1252 の設定で動かす) と同じ。既定の設定 (932) では既定の
//! 地域は日本語 (日本)。FormatMessageA・FormatMessageW の文は 932 の設定で日本語版 Windows 実機
//! (`guest/formatmsg.ja-golden`) と同じ。地域の列挙 (`guest/locales.c`) も 932 の設定で日本語版 Windows 実機
//! (`guest/locales.ja-golden`) と同じ。

#[cfg(test)]
#[path = "common/defaults.rs"]
mod defaults;

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod nls {
    use sake_host_fake::Behavior;
    use sake_testkit::{FORMATMSG, FORMATMSG_EXIT, FORMATMSG_JA_GOLDEN, LOCALES, LOCALES_EXIT, LOCALES_JA_GOLDEN, NLS, NLS_EXIT};

    /// 932 の設定のシステムのメッセージの文・長さ・入れ物の扱いが、日本語版 Windows 実機の出力と同じ。
    #[test]
    fn the_japanese_messages_match_japanese_windows() {
        assert_eq!(super::scenario::matches_windows(FORMATMSG, FORMATMSG_JA_GOLDEN, FORMATMSG_EXIT, Behavior::default()), Ok(()));
    }

    /// 932 の設定の地域の列挙と各地域の名前が、日本語版 Windows 実機の出力と同じ。
    #[test]
    fn the_locales_match_japanese_windows() {
        assert_eq!(super::scenario::matches_windows(LOCALES, LOCALES_JA_GOLDEN, LOCALES_EXIT, Behavior::default()), Ok(()));
    }

    /// 既定の設定では、既定の地域は日本語 (日本) で、ANSI のコードページは 932。
    #[test]
    fn the_default_code_page_is_japanese() {
        assert_eq!(super::defaults::default_settings_print(NLS, NLS_EXIT, &["user.ansicp.w=0x00000004 error=0x000004d2 data=39333200cccccccccccccccc", "system.iso639.w=0x00000003 error=0x000004d2 data=6a6100cccccccccccccccccc"]), Ok(()));
    }
}
