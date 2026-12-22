//! 翻訳した実行: Win32 の関数のゲスト (`guest/<名前>.c`) を、参照実行器と、baseline だけの翻訳した実行と、
//! 最適化の段へ上げる翻訳した実行で動かし、ホストから見えた全てが等しく、標準出力と終了コードが
//! Windows 実機 (`guest/<名前>.golden`) と同じことを確かめる (道具は common/translate.rs)。

#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

#[cfg(test)]
mod translated_api {
    use super::translate::same;
    use sake::end::End;
    use sake_host_fake::Behavior;
    use sake::run::{CodePage, FontList, Options, Program};
    use sake_wasm::dispatch::Limits as CacheLimits;

    /// 参照実行器と翻訳した実行が同じで、標準出力が Windows 実機 (`guest/<名前>.golden`) と同じ、
    /// 標準エラーは空、終了コードも同じ。`code_page` は実行の設定の ANSI コードページ
    /// (CI の Windows 実機と比べるゲストは Western)。
    pub fn matches_golden(exe: &[u8], exit: u32, golden: &[u8], code_page: CodePage) {
        let options = Options { code_page, ..Options::default() };
        let (outcome, seen, _) = same(Program::exe(exe).listing(FontList::Measured), Behavior::default(), options, CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: exit, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(golden));
        assert!(seen.stderr.is_empty(), "{:?}", String::from_utf8_lossy(&seen.stderr));
    }

    /// mutex (CreateMutexA・ReleaseMutex・mutex の待機・捨てられた mutex) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_mutex_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MUTEX, sake_testkit::MUTEX_EXIT, sake_testkit::MUTEX_GOLDEN, CodePage::Japanese);
    }

    /// 壁時計と時刻の変換 (GetSystemTimeAsFileTime・GetTimeZoneInformation・FileTimeToLocalFileTime・FileTimeToSystemTime・time) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_clock_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CLOCK, sake_testkit::CLOCK_EXIT, sake_testkit::CLOCK_GOLDEN, CodePage::Japanese);
    }

    /// 後からの読み込み (LoadLibraryA・FreeLibrary・GetProcAddress) も、翻訳した実行で Windows 実機と同じ。
    #[test]
    fn the_dynamic_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::DYNAMIC, sake_testkit::DYNAMIC_EXIT, sake_testkit::DYNAMIC_GOLDEN, CodePage::Japanese);
    }

    /// マルチメディアの時計
    #[test]
    fn the_mmtimer_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MMTIMER, sake_testkit::MMTIMER_EXIT, sake_testkit::MMTIMER_GOLDEN, CodePage::Japanese);
    }

    /// 資源の像
    #[test]
    fn the_image_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::IMAGE, sake_testkit::IMAGE_EXIT, sake_testkit::IMAGE_GOLDEN, CodePage::Japanese);
    }

    /// ウィンドウの持つ DC
    #[test]
    fn the_owndc_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::OWNDC, sake_testkit::OWNDC_EXIT, sake_testkit::OWNDC_GOLDEN, CodePage::Japanese);
    }

    /// 16 ビットの番地 (接頭辞 0x67): 翻訳したブロックも実効アドレスを 2^16 で回す
    #[test]
    fn the_addr16_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ADDR16, sake_testkit::ADDR16_EXIT, sake_testkit::ADDR16_GOLDEN, CodePage::Japanese);
    }

    /// レジストリ
    #[test]
    fn the_registry_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::REGISTRY, sake_testkit::REGISTRY_EXIT, sake_testkit::REGISTRY_GOLDEN, CodePage::Japanese);
    }

    /// Global と Local のメモリ
    #[test]
    fn the_globalmem_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::GLOBALMEM, sake_testkit::GLOBALMEM_EXIT, sake_testkit::GLOBALMEM_GOLDEN, CodePage::Japanese);
    }

    /// kernel32 の文字列の関数
    #[test]
    fn the_lstr_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::LSTR, sake_testkit::LSTR_EXIT, sake_testkit::LSTR_GOLDEN, CodePage::Japanese);
    }

    /// 旗つきの DLL の読み込み (LoadLibraryExA)
    #[test]
    fn the_loadex_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::LOADEX, sake_testkit::LOADEX_EXIT, sake_testkit::LOADEX_GOLDEN, CodePage::Japanese);
    }

    /// イメージの書き込める節の書くまでの写し (翻訳したブロックの書き込みも写しを私有にする)
    #[test]
    fn the_imgwrite_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::IMGWRITE, sake_testkit::IMGWRITE_EXIT, sake_testkit::IMGWRITE_GOLDEN, CodePage::Japanese);
    }

    /// 文字列の資源 (1252 の設定)
    #[test]
    fn the_loadstr_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::LOADSTR, sake_testkit::LOADSTR_EXIT, sake_testkit::LOADSTR_GOLDEN, CodePage::Western);
    }

    /// GetSystemMetrics の全ての番号 (1252 の設定)
    #[test]
    fn the_metrics_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::METRICS, sake_testkit::METRICS_EXIT, sake_testkit::METRICS_GOLDEN, CodePage::Western);
    }

    /// GetDeviceCaps の全ての番号 (1252 の設定)
    #[test]
    fn the_devcaps_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::DEVCAPS, sake_testkit::DEVCAPS_EXIT, sake_testkit::DEVCAPS_GOLDEN, CodePage::Western);
    }

    /// プロセスで最初の GetSystemMetrics と一度だけの準備 (1252 の設定)
    #[test]
    fn the_metricfirst_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::METRICFIRST, sake_testkit::METRICFIRST_EXIT, sake_testkit::METRICFIRST_GOLDEN, CodePage::Western);
    }

    /// 論理パレットの作成、読み出し、選択、実現 (1252 の設定)
    #[test]
    fn the_palette_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::PALETTE, sake_testkit::PALETTE_EXIT, sake_testkit::PALETTE_GOLDEN, CodePage::Western);
    }

    /// 作ったヒープ (HeapCreate・HeapDestroy と作ったヒープへの確保)
    #[test]
    fn the_heapcreate_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::HEAPCREATE, sake_testkit::HEAPCREATE_EXIT, sake_testkit::HEAPCREATE_GOLDEN, CodePage::Western);
    }

    /// UTF-16 の環境文字列 (1252 の設定)
    #[test]
    fn the_envw_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ENVW, sake_testkit::ENVW_EXIT, sake_testkit::ENVW_GOLDEN, CodePage::Western);
    }

    /// 標準のオブジェクトとペン (1252 の設定)
    #[test]
    fn the_stock_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::STOCK, sake_testkit::STOCK_EXIT, sake_testkit::STOCK_GOLDEN, CodePage::Western);
    }

    /// システムのアイコンとカーソル (1252 の設定)
    #[test]
    fn the_icons_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ICONS, sake_testkit::ICONS_EXIT, sake_testkit::ICONS_GOLDEN, CodePage::Western);
    }

    /// MulDiv (1252 の設定)
    #[test]
    fn the_muldiv_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MULDIV, sake_testkit::MULDIV_EXIT, sake_testkit::MULDIV_GOLDEN, CodePage::Western);
    }

    /// 大文字・小文字の写し (1252 の設定)
    #[test]
    fn the_casemap_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CASEMAP, sake_testkit::CASEMAP_EXIT, sake_testkit::CASEMAP_GOLDEN, CodePage::Western);
    }

    /// 文字の種類 (1252 の設定)
    #[test]
    fn the_ctype_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CTYPE, sake_testkit::CTYPE_EXIT, sake_testkit::CTYPE_GOLDEN, CodePage::Western);
    }

    /// WideCharToMultiByte(932) の WC_COMPOSITECHECK (1252 の設定)
    #[test]
    fn the_compcheck_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::COMPCHECK, sake_testkit::COMPCHECK_EXIT, sake_testkit::COMPCHECK_GOLDEN, CodePage::Western);
    }

    /// プロセスの ID と擬似ハンドル (1252 の設定)
    #[test]
    fn the_procid_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::PROCID, sake_testkit::PROCID_EXIT, sake_testkit::PROCID_GOLDEN, CodePage::Western);
    }

    /// 資源のアクセラレータの表 (1252 の設定)
    #[test]
    fn the_accel_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ACCEL, sake_testkit::ACCEL_EXIT, sake_testkit::ACCEL_GOLDEN, CodePage::Western);
    }

    /// Windows のディレクトリ (1252 の設定)
    #[test]
    fn the_windir_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::WINDIR, sake_testkit::WINDIR_EXIT, sake_testkit::WINDIR_GOLDEN, CodePage::Western);
    }

    /// 現在のディレクトリ (1252 の設定)
    #[test]
    fn the_curdir_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CURDIR, sake_testkit::CURDIR_EXIT, sake_testkit::CURDIR_GOLDEN, CodePage::Western);
    }

    /// 名前つきの mutex (1252 の設定)
    #[test]
    fn the_namedmutex_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::NAMEDMUTEX, sake_testkit::NAMEDMUTEX_EXIT, sake_testkit::NAMEDMUTEX_GOLDEN, CodePage::Western);
    }

    /// 地域の既定と地域の情報の表 (1252 の設定)
    #[test]
    fn the_lcdump_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::LCDUMP, sake_testkit::LCDUMP_EXIT, sake_testkit::LCDUMP_GOLDEN, CodePage::Western);
    }

    /// メモリの領域を問う (VirtualQuery)
    #[test]
    fn the_vquery_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::VQUERY, sake_testkit::VQUERY_EXIT, sake_testkit::VQUERY_GOLDEN, CodePage::Japanese);
    }

    /// 確定を戻した頁を、翻訳したブロックが速い経路の表に載せた後で読む
    #[test]
    fn the_decommitread_scenario_translated_matches_windows() {
        let (outcome, seen, _) = same(sake_testkit::DECOMMITREAD, Behavior::default(), Options::default(), CacheLimits::DEFAULT);
        assert!(
            matches!(&outcome.end, End::Exited { code, exception: Some(_) } if *code == sake_testkit::DECOMMITREAD_EXIT),
            "{:?}",
            outcome.end
        );
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::DECOMMITREAD_GOLDEN));
    }

    /// キーボードの配列
    #[test]
    fn the_keyboard_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::KEYBOARD, sake_testkit::KEYBOARD_EXIT, sake_testkit::KEYBOARD_GOLDEN, CodePage::Japanese);
    }

    /// 既定の ANSI コードページ
    #[test]
    fn the_acp_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ACP, sake_testkit::ACP_EXIT, sake_testkit::ACP_GOLDEN, CodePage::Western);
    }

    /// 多バイトの文字の種類
    #[test]
    fn the_mbcs_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MBCS, sake_testkit::MBCS_EXIT, sake_testkit::MBCS_GOLDEN, CodePage::Western);
    }

    /// 地域の情報
    #[test]
    fn the_nls_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::NLS, sake_testkit::NLS_EXIT, sake_testkit::NLS_GOLDEN, CodePage::Western);
    }

    /// OS の版
    #[test]
    fn the_version_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::VERSION, sake_testkit::VERSION_EXIT, sake_testkit::VERSION_GOLDEN, CodePage::Western);
    }

    /// 枠つきのウィンドウのシナリオを翻訳して動かしても、Windows 実機と同じ。
    #[test]
    fn the_frame_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FRAME, sake_testkit::FRAME_EXIT, sake_testkit::FRAME_GOLDEN, CodePage::Western);
    }

    /// SDL 1.2 のウィンドウのシナリオを翻訳して動かしても、Windows 実機と同じ。
    #[test]
    fn the_sdlwindow_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SDLWINDOW, sake_testkit::SDLWINDOW_EXIT, sake_testkit::SDLWINDOW_GOLDEN, CodePage::Western);
    }

    /// 画面の縦断シナリオを翻訳で動かしても、Windows 実機と同じ。
    #[test]
    fn the_screen_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SCREEN, sake_testkit::SCREEN_EXIT, sake_testkit::SCREEN_GOLDEN, CodePage::Western);
    }

    /// カーソルの縦断シナリオを翻訳で動かしても、Windows 実機と同じ。
    #[test]
    fn the_cursor_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CURSOR, sake_testkit::CURSOR_EXIT, sake_testkit::CURSOR_GOLDEN, CodePage::Western);
    }

    /// ジョイスティックの縦断シナリオを翻訳で動かしても、Windows 実機と同じ。
    #[test]
    fn the_joystick_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::JOYSTICK, sake_testkit::JOYSTICK_EXIT, sake_testkit::JOYSTICK_GOLDEN, CodePage::Western);
    }

    /// プロセスのヒープの縦断シナリオを翻訳で動かしても、Windows 実機と同じ。
    #[test]
    fn the_heap_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::HEAP, sake_testkit::HEAP_EXIT, sake_testkit::HEAP_GOLDEN, CodePage::Western);
    }

    /// セマフォの縦断シナリオを翻訳で動かしても、Windows 実機と同じ。
    #[test]
    fn the_semaphore_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SEMAPHORE, sake_testkit::SEMAPHORE_EXIT, sake_testkit::SEMAPHORE_GOLDEN, CodePage::Western);
    }

    /// マウスの離れの追跡
    #[test]
    fn the_track_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::TRACK, sake_testkit::TRACK_EXIT, sake_testkit::TRACK_GOLDEN, CodePage::Western);
    }

    /// マウスの捕まえ
    #[test]
    fn the_capture_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CAPTURE, sake_testkit::CAPTURE_EXIT, sake_testkit::CAPTURE_GOLDEN, CodePage::Western);
    }

    /// 暦 (msvcrt の gmtime・localtime)
    #[test]
    fn the_calendar_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CALENDAR, sake_testkit::CALENDAR_EXIT, sake_testkit::CALENDAR_GOLDEN, CodePage::Western);
    }

    /// 正接 (msvcrt の tan)
    #[test]
    fn the_tangent_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::TANGENT, sake_testkit::TANGENT_EXIT, sake_testkit::TANGENT_GOLDEN, CodePage::Western);
    }

    /// ディレクトリを作る・消すとファイルを消すシナリオ (folders) を翻訳して実行しても Windows 実機の出力と同じ。
    #[test]
    fn the_folders_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FOLDERS, sake_testkit::FOLDERS_EXIT, sake_testkit::FOLDERS_GOLDEN, CodePage::Western);
    }

    /// waveOut のエラーの文のシナリオ (wavetext) を翻訳して実行しても Windows 実機の出力と同じ。
    #[test]
    fn the_wavetext_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::WAVETEXT, sake_testkit::WAVETEXT_EXIT, sake_testkit::WAVETEXT_GOLDEN, CodePage::Western);
    }

    /// アトムとウィンドウのプロパティ (1252 の設定)
    #[test]
    fn the_atoms_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ATOMS, sake_testkit::ATOMS_EXIT, sake_testkit::ATOMS_GOLDEN, CodePage::Western);
    }

    /// SystemParametersInfoA (1252 の設定)
    #[test]
    fn the_spi_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SPI, sake_testkit::SPI_EXIT, sake_testkit::SPI_GOLDEN, CodePage::Western);
    }

    /// SystemParametersInfoA と GetSystemMetrics の一度だけの準備 (1252 の設定)
    #[test]
    fn the_spifirst_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SPIFIRST, sake_testkit::SPIFIRST_EXIT, sake_testkit::SPIFIRST_GOLDEN, CodePage::Western);
    }

    /// 実行ファイルの資源のカーソル (1252 の設定)
    #[test]
    fn the_rescursor_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::RESCURSOR, sake_testkit::RESCURSOR_EXIT, sake_testkit::RESCURSOR_GOLDEN, CodePage::Western);
    }

    /// 画面 (モニター) の関数 (1252 の設定)
    #[test]
    fn the_monitors_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MONITORS, sake_testkit::MONITORS_EXIT, sake_testkit::MONITORS_GOLDEN, CodePage::Western);
    }

    /// 論理フォント (1252 の設定)
    #[test]
    fn the_fonts_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FONTS, sake_testkit::FONTS_EXIT, sake_testkit::FONTS_GOLDEN, CodePage::Western);
    }

    /// 吉里吉里2 と同じ順の user32 の関数の後の SystemParametersInfoA (1252 の設定)
    #[test]
    fn the_spikrkr_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SPIKRKR, sake_testkit::SPIKRKR_EXIT, sake_testkit::SPIKRKR_GOLDEN, CodePage::Western);
    }

    /// 実行ファイルの資源のアイコン (1252 の設定)
    #[test]
    fn the_resicon_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::RESICON, sake_testkit::RESICON_EXIT, sake_testkit::RESICON_GOLDEN, CodePage::Western);
    }

    /// OEM の文字と ANSI の文字の変換 (1252 の設定、OEM は 437)
    #[test]
    fn the_oemchar_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::OEMCHAR, sake_testkit::OEMCHAR_EXIT, sake_testkit::OEMCHAR_GOLDEN, CodePage::Western);
    }

    /// 資源のメニューとメニューつきのウィンドウ (1252 の設定)
    #[test]
    fn the_menu_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MENU, sake_testkit::MENU_EXIT, sake_testkit::MENU_GOLDEN, CodePage::Western);
    }

    /// COM の初期化 (CoInitialize・CoUninitialize) (1252 の設定)
    #[test]
    fn the_coinit_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::COINIT, sake_testkit::COINIT_EXIT, sake_testkit::COINIT_GOLDEN, CodePage::Western);
    }

    /// タイマの能力 (timeGetDevCaps) (1252 の設定)
    #[test]
    fn the_timecaps_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::TIMECAPS, sake_testkit::TIMECAPS_EXIT, sake_testkit::TIMECAPS_GOLDEN, CodePage::Western);
    }

    /// 小文字への写しと次の文字 (1252 の設定)
    #[test]
    fn the_charlower_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CHARLOWER, sake_testkit::CHARLOWER_EXIT, sake_testkit::CHARLOWER_GOLDEN, CodePage::Western);
    }

    /// Delphi の TApplication のウィンドウ (1252 の設定)
    #[test]
    fn the_delphiapp_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::DELPHIAPP, sake_testkit::DELPHIAPP_EXIT, sake_testkit::DELPHIAPP_GOLDEN, CodePage::Western);
    }

    /// 止めて作るスレッド (1252 の設定)
    #[test]
    fn the_suspended_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SUSPENDED, sake_testkit::SUSPENDED_EXIT, sake_testkit::SUSPENDED_GOLDEN, CodePage::Western);
    }

    /// プロセスとスレッドの CPU の割り当て (1252 の設定)
    #[test]
    fn the_affinity_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::AFFINITY, sake_testkit::AFFINITY_EXIT, sake_testkit::AFFINITY_GOLDEN, CodePage::Western);
    }

    /// 吉里吉里2 の起動の初めの kernel32 の小さな関数 (1252 の設定)
    #[test]
    fn the_krkrboot_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::KRKRBOOT, sake_testkit::KRKRBOOT_EXIT, sake_testkit::KRKRBOOT_GOLDEN, CodePage::Western);
    }

    /// ミキサー (mixerGetNumDevs・mixerOpen・mixerGetDevCapsA・mixerGetLineInfoA・mixerClose) (1252 の設定)
    #[test]
    fn the_mixer_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MIXER, sake_testkit::MIXER_EXIT, sake_testkit::MIXER_GOLDEN, CodePage::Western);
    }

    /// GetTickCount の進み方 (1252 の設定)
    #[test]
    fn the_tickcount_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::TICKCOUNT, sake_testkit::TICKCOUNT_EXIT, sake_testkit::TICKCOUNT_GOLDEN, CodePage::Western);
    }

    /// MCI の文字列の命令 (mciSendStringA) (1252 の設定)
    #[test]
    fn the_mcistring_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MCISTRING, sake_testkit::MCISTRING_EXIT, sake_testkit::MCISTRING_GOLDEN, CodePage::Western);
    }

    /// セキュリティ属性つきの CreateFileA (1252 の設定)
    #[test]
    fn the_filesec_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FILESEC, sake_testkit::FILESEC_EXIT, sake_testkit::FILESEC_GOLDEN, CodePage::Western);
    }

    /// ファイルの検索 (1252 の設定)
    #[test]
    fn the_findfile_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FINDFILE, sake_testkit::FINDFILE_EXIT, sake_testkit::FINDFILE_GOLDEN, CodePage::Western);
    }

    /// 吉里吉里2 の起動の道筋と版の関数 (1252 の設定)
    #[test]
    fn the_krkrpaths_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::KRKRPATHS, sake_testkit::KRKRPATHS_EXIT, sake_testkit::KRKRPATHS_GOLDEN, CodePage::Western);
    }

    /// 画面と同じ形式のビットマップの画素 (1252 の設定)
    #[test]
    fn the_devbitmap_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::DEVBITMAP, sake_testkit::DEVBITMAP_EXIT, sake_testkit::DEVBITMAP_GOLDEN, CodePage::Western);
    }

    /// 吉里吉里2 が乱数の種を集める関数 (1252 の設定)
    #[test]
    fn the_krkrmisc_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::KRKRMISC, sake_testkit::KRKRMISC_EXIT, sake_testkit::KRKRMISC_GOLDEN, CodePage::Western);
    }

    /// W 版のファイルの関数 (1252 の設定)
    #[test]
    fn the_widefiles_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::WIDEFILES, sake_testkit::WIDEFILES_EXIT, sake_testkit::WIDEFILES_GOLDEN, CodePage::Western);
    }

    /// ウィンドウの持ち主のスレッドとプロセス (1252 の設定)
    #[test]
    fn the_wndthread_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::WNDTHREAD, sake_testkit::WNDTHREAD_EXIT, sake_testkit::WNDTHREAD_GOLDEN, CodePage::Western);
    }

    /// FILETIME と DOS の日時 (1252 の設定)
    #[test]
    fn the_dostime_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::DOSTIME, sake_testkit::DOSTIME_EXIT, sake_testkit::DOSTIME_GOLDEN, CodePage::Western);
    }

    /// ウィンドウの題名を読む関数 (1252 の設定)
    #[test]
    fn the_wintext_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::WINTEXT, sake_testkit::WINTEXT_EXIT, sake_testkit::WINTEXT_GOLDEN, CodePage::Western);
    }

    /// 実行ファイルの資源を引く関数 (1252 の設定)
    #[test]
    fn the_findres_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FINDRES, sake_testkit::FINDRES_EXIT, sake_testkit::FINDRES_GOLDEN, CodePage::Western);
    }

    /// DC の状態と色の関数 (1252 の設定)
    #[test]
    fn the_dcstate_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::DCSTATE, sake_testkit::DCSTATE_EXIT, sake_testkit::DCSTATE_GOLDEN, CodePage::Western);
    }

    /// ASCII でない実行ファイルの名前 (1252 の設定)
    #[test]
    fn the_exename_scenario_translated_matches_windows() {
        let name = sake::run::ExeName::new(sake_testkit::EXENAME_FILE).expect("名前");
        let program = sake::run::Program::exe(sake_testkit::EXENAME).named(name);
        let (outcome, seen, _) = same(program, Behavior::default(), Options { code_page: CodePage::Western, ..Options::default() }, CacheLimits::DEFAULT);
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::EXENAME_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(&seen.stdout), String::from_utf8_lossy(sake_testkit::EXENAME_GOLDEN));
    }

    /// メニューの項目の印 (SetMenuItemInfoA・GetMenuState) (1252 の設定)
    #[test]
    fn the_menustate_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MENUSTATE, sake_testkit::MENUSTATE_EXIT, sake_testkit::MENUSTATE_GOLDEN, CodePage::Western);
    }

    /// ウィンドウのメニューを替える関数 (SetMenu・DrawMenuBar) (1252 の設定)
    #[test]
    fn the_setmenu_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SETMENU, sake_testkit::SETMENU_EXIT, sake_testkit::SETMENU_GOLDEN, CodePage::Western);
    }

    /// SetMenu が最後のエラーを 0 にする場合 (1252 の設定)
    #[test]
    fn the_setmenuerr_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SETMENUERR, sake_testkit::SETMENUERR_EXIT, sake_testkit::SETMENUERR_GOLDEN, CodePage::Western);
    }

    /// メニューの項目を消す関数 (DeleteMenu) (1252 の設定)
    #[test]
    fn the_killmenu_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::KILLMENU, sake_testkit::KILLMENU_EXIT, sake_testkit::KILLMENU_GOLDEN, CodePage::Western);
    }

    /// 枠とメニューのあるウィンドウを見せる関数 (ShowWindow・UpdateWindow) (1252 の設定)
    #[test]
    fn the_showframed_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::SHOWFRAMED, sake_testkit::SHOWFRAMED_EXIT, sake_testkit::SHOWFRAMED_GOLDEN, CodePage::Western);
    }

    /// メニューの行を並べ直すときの WM_GETICON と最後のエラー (DrawMenuBar・SetMenu) (1252 の設定)
    #[test]
    fn the_menuicon_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::MENUICON, sake_testkit::MENUICON_EXIT, sake_testkit::MENUICON_GOLDEN, CodePage::Western);
    }

    /// 題名の欄のある重なるウィンドウを作る間に最後のエラーが 0 になる時 (CreateWindowExA) (1252 の設定)
    #[test]
    fn the_createerr_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CREATEERR, sake_testkit::CREATEERR_EXIT, sake_testkit::CREATEERR_GOLDEN, CodePage::Western);
    }

    /// アイコンを持つクラスのウィンドウを作る間の最後のエラー (CreateWindowExA) (1252 の設定)
    #[test]
    fn the_iconerr_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ICONERR, sake_testkit::ICONERR_EXIT, sake_testkit::ICONERR_GOLDEN, CodePage::Western);
    }

    /// プロセスで最初の CreateWindowExA の最後のエラーの準備 (onceadjust) (1252 の設定)
    #[test]
    fn the_onceadjust_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEADJUST, sake_testkit::ONCEADJUST_EXIT, sake_testkit::ONCEADJUST_GOLDEN, CodePage::Western);
    }

    /// プロセスで最初の CreateWindowExA の最後のエラーの準備 (oncemetrics) (1252 の設定)
    #[test]
    fn the_oncemetrics_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEMETRICS, sake_testkit::ONCEMETRICS_EXIT, sake_testkit::ONCEMETRICS_GOLDEN, CodePage::Western);
    }

    /// プロセスで最初の CreateWindowExA の最後のエラーの準備 (oncemenu) (1252 の設定)
    #[test]
    fn the_oncemenu_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEMENU, sake_testkit::ONCEMENU_EXIT, sake_testkit::ONCEMENU_GOLDEN, CodePage::Western);
    }

    /// IDI_APPLICATION のクラスのプロセスで最初のウィンドウの最後のエラー (CreateWindowExA) (1252 の設定)
    #[test]
    fn the_iconfirst_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ICONFIRST, sake_testkit::ICONFIRST_EXIT, sake_testkit::ICONFIRST_GOLDEN, CodePage::Western);
    }

    /// SM_CXSIZE の準備を NScripter の先の user32 の関数が済ませないか (1252 の設定)
    #[test]
    fn the_onceinfo_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEINFO, sake_testkit::ONCEINFO_EXIT, sake_testkit::ONCEINFO_GOLDEN, CodePage::Western);
    }

    /// SM_CXSIZE の準備 (oncepopup) (1252 の設定)
    #[test]
    fn the_oncepopup_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEPOPUP, sake_testkit::ONCEPOPUP_EXIT, sake_testkit::ONCEPOPUP_GOLDEN, CodePage::Western);
    }

    /// SM_CXSIZE の準備 (onceadjustex) (1252 の設定)
    #[test]
    fn the_onceadjustex_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEADJUSTEX, sake_testkit::ONCEADJUSTEX_EXIT, sake_testkit::ONCEADJUSTEX_GOLDEN, CodePage::Western);
    }

    /// SM_CXSIZE の準備 (oncemisc) (1252 の設定)
    #[test]
    fn the_oncemisc_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEMISC, sake_testkit::ONCEMISC_EXIT, sake_testkit::ONCEMISC_GOLDEN, CodePage::Western);
    }

    /// SM_CXSIZE の準備 (iconadjust) (1252 の設定)
    #[test]
    fn the_iconadjust_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ICONADJUST, sake_testkit::ICONADJUST_EXIT, sake_testkit::ICONADJUST_GOLDEN, CodePage::Western);
    }

    /// SM_CXSIZE の準備 (oncesetitem) (1252 の設定)
    #[test]
    fn the_oncesetitem_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCESETITEM, sake_testkit::ONCESETITEM_EXIT, sake_testkit::ONCESETITEM_GOLDEN, CodePage::Western);
    }

    /// SM_CXSIZE の準備 (onceinput) (1252 の設定)
    #[test]
    fn the_onceinput_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEINPUT, sake_testkit::ONCEINPUT_EXIT, sake_testkit::ONCEINPUT_GOLDEN, CodePage::Western);
    }

    /// プロセスで最初の GetSystemMetrics の準備 (oncedraw) (1252 の設定)
    #[test]
    fn the_oncedraw_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEDRAW, sake_testkit::ONCEDRAW_EXIT, sake_testkit::ONCEDRAW_GOLDEN, CodePage::Western);
    }

    /// プロセスで最初の GetSystemMetrics の準備 (oncepeek) (1252 の設定)
    #[test]
    fn the_oncepeek_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::ONCEPEEK, sake_testkit::ONCEPEEK_EXIT, sake_testkit::ONCEPEEK_GOLDEN, CodePage::Western);
    }

    /// JPEG を OleLoadPicture で読む (CreateStreamOnHGlobal・IPicture) (1252 の設定)
    #[test]
    fn the_olepicture_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::OLEPICTURE, sake_testkit::OLEPICTURE_EXIT, sake_testkit::OLEPICTURE_GOLDEN, CodePage::Western);
    }

    /// ビットマップを選んだメモリ DC の GetDeviceCaps (1252 の設定)
    #[test]
    fn the_dibcaps_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::DIBCAPS, sake_testkit::DIBCAPS_EXIT, sake_testkit::DIBCAPS_GOLDEN, CodePage::Western);
    }

    /// TranslateAcceleratorA (NScripter のメッセージの繰り返し) (1252 の設定)
    #[test]
    fn the_translateaccel_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::TRANSLATEACCEL, sake_testkit::TRANSLATEACCEL_EXIT, sake_testkit::TRANSLATEACCEL_GOLDEN, CodePage::Western);
    }

    /// CreateFontA の引数から作る論理フォント (1252 の設定)
    #[test]
    fn the_createfont_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::CREATEFONT, sake_testkit::CREATEFONT_EXIT, sake_testkit::CREATEFONT_GOLDEN, CodePage::Western);
    }

    /// InsertMenuItemA と GetMenuStringA (1252 の設定)
    #[test]
    fn the_insertmenu_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::INSERTMENU, sake_testkit::INSERTMENU_EXIT, sake_testkit::INSERTMENU_GOLDEN, CodePage::Western);
    }

    /// 書体の列挙 (1252 の設定)
    #[test]
    fn the_fontenum_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FONTENUM, sake_testkit::FONTENUM_EXIT, sake_testkit::FONTENUM_GOLDEN, CodePage::Western);
    }

    /// DC に論理フォントを選ぶ (1252 の設定)
    #[test]
    fn the_fontselect_scenario_translated_matches_windows() {
        matches_golden(sake_testkit::FONTSELECT, sake_testkit::FONTSELECT_EXIT, sake_testkit::FONTSELECT_GOLDEN, CodePage::Western);
    }

    /// 書体の列挙 (932 の設定)。日本語の Windows 11 の PC で同じゲストを動かした出力 (guest/fontenum.932.txt) と比べる
    #[test]
    fn the_fontenum_scenario_on_japanese_windows_matches() {
        matches_golden(sake_testkit::FONTENUM, sake_testkit::FONTENUM_EXIT, include_bytes!("../../../guest/fontenum.932.txt"), CodePage::Japanese);
    }
}
