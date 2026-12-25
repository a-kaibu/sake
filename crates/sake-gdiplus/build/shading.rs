//! GDI+ の文字の濃さの表を、コントラスト (0 から 12) ごとに計算する。
//!
//! 指数 γ は 1 + コントラスト / 10 (CI の Windows の guest/gdipstr.golden の `contrast` と `color` の行で測った)。
//! 倍精度で計算して丸めた値で、どの値も二つの整数の真ん中から十分に離れていなければ、ビルドを失敗させる。

use sake_tablegen::Lines;

/// コントラストの最大。
const LAST: u8 = 12;
/// 真ん中からこれより近い値は、計算の誤差で丸めの向きが変わりうる。
const NARROW: f64 = 1e-9;

/// 255 × (`value` / 255) の `power` 乗に最も近い整数。
fn shade(value: f64, power: f64) -> Result<u8, String> {
    let exact = 255.0 * libm::pow(value / 255.0, power);
    let whole = exact.round();
    if (exact - whole).abs() > 0.5 - NARROW {
        return Err(format!("丸めの向きの決まらない値: {value} の {power} 乗"));
    }
    (0..=u8::MAX).find(|byte| f64::from(*byte) == whole).ok_or_else(|| format!("範囲の外の値: {whole}"))
}

/// 三つの表の Rust の文章。
pub fn generate() -> Result<String, String> {
    let (mut inks, mut linear, mut curved) = (Vec::new(), Vec::new(), Vec::new());
    for contrast in 0..=LAST {
        let gamma = 1.0 + f64::from(contrast) / 10.0;
        // 標本の数 n の覆いは min(n, 15) × 17。
        let ink = |count: u8| shade(255.0 - f64::from(count.min(15)) * 17.0, 1.0 / gamma).map(|left| u8::MAX.saturating_sub(left));
        inks.push((0..=16).map(ink).collect::<Result<Vec<u8>, String>>()?);
        linear.push((0..=u8::MAX).map(|value| shade(f64::from(value), gamma)).collect::<Result<Vec<u8>, String>>()?);
        curved.push((0..=u8::MAX).map(|value| shade(f64::from(value), 1.0 / gamma)).collect::<Result<Vec<u8>, String>>()?);
    }
    let mut table = String::new();
    let mut put = |doc: &str, name: &str, width: usize, rows: &[Vec<u8>]| {
        table.item(doc, format_args!("static {name}: [[u8; {width}]; {}] = {rows:?};", rows.len()));
    };
    put("コントラストと、画素の 16 の標本のうち塗る数ごとの不透明度。", "INKS", 17, &inks);
    put("コントラストごとの、色の値の光の強さ。", "LINEAR", 256, &linear);
    put("コントラストごとの、光の強さの色の値。", "CURVED", 256, &curved);
    Ok(table)
}
