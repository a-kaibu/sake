//! 下線と取り消し線の太さと位置。
//!
//! Windows 実機 (guest/dwunder.golden) に一致する規則。

/// 書体の設計の寸法 (GetMetrics の 10 語: 単位の数、上、下、行の間、大文字の高さ、小文字の高さ、下線の位置と太さ、取り消し線の位置と太さ)。
pub type Metrics = [u16; 10];

/// 字の大きさに合わせた下線か取り消し線の寸法。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    /// 太さ。
    pub thickness: f32,
    /// 基線からの下向きのずれ。
    pub offset: f32,
}

/// 書体の設計の寸法 `units` を字の大きさ `size` に合わせた長さ。
fn scaled(metrics: &Metrics, units: u16, size: f32) -> f32 {
    let [unit, ..] = *metrics;
    f32::from(units.cast_signed()) * size / f32::from(unit)
}

/// 書体 `metrics` の、大きさ `size` の下線と、大文字の高さ。
///
/// # 契約
/// - 後: 設計の寸法に比例した値 @test(the_rules_follow_the_size) @test(the_rules_grow_with_the_size)
#[must_use]
pub fn underline(metrics: &Metrics, size: f32) -> (Rule, f32) {
    let [_, _, _, _, tall, _, place, thick, _, _] = *metrics;
    (Rule { thickness: scaled(metrics, thick, size), offset: -scaled(metrics, place, size) }, scaled(metrics, tall, size))
}

/// 書体 `metrics` の、大きさ `size` の取り消し線。
///
/// # 契約
/// - 後: 設計の寸法に比例した値 @test(the_rules_follow_the_size) @test(the_rules_grow_with_the_size)
#[must_use]
pub fn strikethrough(metrics: &Metrics, size: f32) -> Rule {
    let [_, _, _, _, _, _, _, _, place, thick] = *metrics;
    Rule { thickness: scaled(metrics, thick, size), offset: -scaled(metrics, place, size) }
}

/// つながる下線の一つの部分。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// 幅。
    pub width: f32,
    /// その書体の下線。
    pub rule: Rule,
    /// その書体の大文字の高さ。
    pub height: f32,
}

/// 左から並ぶ、下線の途切れない `parts` の、幅で重みを付けた太さと位置の平均と、最も高い字の高さ。
///
/// # 契約
/// - 後: 太さと位置はそれぞれの部分の最小と最大の間 @test(the_joined_rule_stays_between_its_parts)
#[must_use]
pub fn averaged(parts: &[Part]) -> (Rule, f32) {
    let (mut width, mut thickness, mut offset, mut tallest) = (0.0, 0.0, 0.0, 0.0_f32);
    for part in parts {
        width += part.width;
        thickness += part.rule.thickness * part.width;
        offset += part.rule.offset * part.width;
        tallest = tallest.max(part.height);
    }
    (Rule { thickness: thickness / width, offset: offset / width }, tallest)
}
