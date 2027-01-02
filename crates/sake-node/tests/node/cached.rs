//! `--cache` で残した翻訳を次の実行が使う (Windows の実行ファイル)。

use sake_testkit::{HEADLESS_EXIT, HEADLESS_GOLDEN};

use crate::common::{number, run_args};
use crate::tools::*;

/// 二回目は、残した翻訳を読んで訳し直さず、一回目と同じ出力になる。壊れた保存は読まずに訳し直す。
#[test]
fn kept_windows_translations_serve_the_next_run() {
    let dir = guests("cached");
    let cache = dir.join("headless.translations");
    std::fs::remove_file(&cache).ok();
    let run = || run_args(&dir, "headless.exe", false, &["--cache", cache.to_str().unwrap()]);
    let first = run();
    let second = run();
    let exit = i32::try_from(HEADLESS_EXIT).unwrap();
    assert_eq!((first.code, second.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&second.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    let translated = |ran: &crate::common::Ran| number(&ran.metrics, "translated");
    assert!(translated(&second) * 10 < translated(&first), "{} {}", translated(&first), translated(&second));
    std::fs::write(&cache, b"broken").unwrap();
    let again = run();
    assert_eq!((again.code, translated(&again)), (first.code, translated(&first)));
}
