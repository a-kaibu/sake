//! DirectShow (quartz.dll) のゲストを、日本語版 Windows 実機の出力と比べる試験。

use super::japanese::matches_japanese_windows;

/// `guest/dsalloc.c` (DirectShow のメモリの割り当て役と、RenderFile の名前) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dsalloc_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dsalloc"), Ok(()));
}

/// `guest/dsgone.c` (描き手が外れるときの知らせと、フィルタグラフを解放するときに外す順) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dsgone_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dsgone"), Ok(()));
}

/// `guest/dsmovie.c` (自作の描き手で MPEG-1 の動画を流すフィルタグラフ) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dsmovie_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dsmovie"), Ok(()));
}

/// `guest/dspins.c` (動画の分け手と復号器のつなぎ口) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dspins_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dspins"), Ok(()));
}

/// `guest/dstimes.c` (動画の長さと絵の時刻) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dstimes_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dstimes"), Ok(()));
}
