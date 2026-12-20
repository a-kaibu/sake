//! 地域の情報 (GetLocaleInfoA) の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

/// 画面の言語の表の任意の種類と任意の地域で、日本語の設定の値は画面の言語の表から引き、0 で終わる。
/// 表に無い種類が英語の画面の表と同じになることは、試験 japanese_screen_names_come_first が測った全ての種類で確かめる
/// (記号の種類で 160 余りの表を引くと 300 秒に収まらない)。
#[kani::proof]
#[kani::unwind(20)]
fn kernel32_japanese_screen_names() {
    let index: usize = kani::any();
    kani::assume(index < super::JAPANESE_SCREEN.len());
    let Some(&(kind, _, _)) = super::JAPANESE_SCREEN.get(index) else { return };
    super::japanese_screen_holds(kind, kani::any());
}
