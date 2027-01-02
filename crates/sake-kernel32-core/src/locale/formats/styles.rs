//! 地域ごとの数と通貨の書式の値 (guest/numfmt.golden で測った地域)。

/// 数の並べ方の共通の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    /// 小数の桁数。
    pub digits: u32,
    /// 整数の部が 0 のとき 0 を書くか。
    pub leading_zero: bool,
    /// 桁区切りの組 (`NUMBERFMT.Grouping`)。
    pub grouping: u32,
    /// 小数点。
    pub decimal: Vec<u16>,
    /// 桁区切り。
    pub thousand: Vec<u16>,
}

/// 数の書式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Number {
    /// 並べ方。
    pub style: Style,
    /// 負の数の並びの番号。
    pub negative: u32,
}

/// 通貨の書式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Currency {
    /// 並べ方。
    pub style: Style,
    /// 正の数の並びの番号。
    pub positive: u32,
    /// 負の数の並びの番号。
    pub negative: u32,
    /// 通貨の記号。
    pub symbol: Vec<u16>,
}

/// 地域の表の一行。
struct Row {
    id: u32,
    decimal: &'static str,
    thousand: &'static str,
    symbol: &'static str,
    currency_digits: u32,
    positive: u32,
    negative: u32,
}

const fn row(id: u32, [decimal, thousand, symbol]: [&'static str; 3], [currency_digits, positive, negative]: [u32; 3]) -> Row {
    Row { id, decimal, thousand, symbol, currency_digits, positive, negative }
}

/// 測った地域。数はどの地域も小数 2 桁、3 桁区切り、負は `-1`。通貨の区切りはどの地域も数と同じ。
const ROWS: [Row; 12] = [
    row(0x007F, [".", ",", "\u{a4}"], [2, 0, 0]),
    row(0x0407, [",", ".", "\u{20ac}"], [2, 3, 8]),
    row(0x0409, [".", ",", "$"], [2, 0, 0]),
    row(0x040C, [",", "\u{202f}", "\u{20ac}"], [2, 3, 8]),
    row(0x0410, [",", ".", "\u{20ac}"], [2, 3, 8]),
    row(0x0411, [".", ",", "\u{a5}"], [0, 0, 1]),
    row(0x0412, [".", ",", "\u{20a9}"], [0, 0, 1]),
    row(0x0416, [",", ".", "R$"], [2, 2, 9]),
    row(0x0419, [",", "\u{a0}", "\u{20bd}"], [2, 3, 8]),
    row(0x0804, [".", ",", "\u{a5}"], [2, 0, 2]),
    row(0x0809, [".", ",", "\u{a3}"], [2, 0, 1]),
    row(0x0C0A, [",", ".", "\u{20ac}"], [2, 3, 8]),
];

fn found(id: u32) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.id == id)
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn style_of(row: &Row, digits: u32) -> Style {
    Style { digits, leading_zero: true, grouping: 3, decimal: units(row.decimal), thousand: units(row.thousand) }
}

/// 地域 `id` の数の書式。
///
/// # 契約
/// - 拒む: 測っていない地域は `None`
/// - 後: 表の値 @test(measured_locales)
#[must_use]
pub fn number_of(id: u32) -> Option<Number> {
    found(id).map(|row| Number { style: style_of(row, 2), negative: 1 })
}

/// 地域 `id` の通貨の書式。
///
/// # 契約
/// - 拒む: 測っていない地域は `None`
/// - 後: 表の値 @test(measured_locales)
#[must_use]
pub fn currency_of(id: u32) -> Option<Currency> {
    found(id).map(|row| Currency { style: style_of(row, row.currency_digits), positive: row.positive, negative: row.negative, symbol: units(row.symbol) })
}
