//! 地域の情報 (GetLocaleInfoA) の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

/// 任意の種類と地域で、日本語の設定の値は画面の言語の表が先で、他の種類は英語の画面の表と同じ。値は 0 で終わる。
#[kani::proof]
#[kani::unwind(170)]
fn kernel32_japanese_screen_names() {
    super::japanese_screen_holds(kani::any(), kani::any());
}
