//! 書いた記録の読み方。

use super::*;

/// 読めない記録の理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    /// 行の番号 (1 から)。
    pub line: usize,
    /// 理由。
    pub why: &'static str,
}

impl core::fmt::Display for ReadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} 行目: {}", self.line, self.why)
    }
}

/// 全体の行を読む。
pub(super) fn read_meta(line: &str) -> Option<Meta> {
    let rest = line.strip_prefix("meta ")?;
    let mut fields = BTreeMap::new();
    for field in rest.split(' ') {
        let (key, value) = field.split_once('=')?;
        if fields.insert(key, value.parse::<u64>().ok()?).is_some() {
            return None;
        }
    }
    let take = |fields: &mut BTreeMap<&str, u64>, key: &str| fields.remove(key);
    let meta = Meta {
        unbalanced: take(&mut fields, "unbalanced")?,
        clock_reads: take(&mut fields, "clock_reads")?,
        read_cost_ns: take(&mut fields, "read_cost_ns")?,
        sampling: NonZeroU64::new(take(&mut fields, "sampling")?),
        dropped: take(&mut fields, "dropped")?,
    };
    fields.is_empty().then_some(meta)
}

/// 節の行を読む。
pub(super) fn read_row(line: &str) -> Option<Row> {
    let rest = line.strip_prefix("row ")?;
    let (values, stack) = rest.split_once('\t')?;
    let mut numbers = values.split(' ').map(|value| value.parse::<u64>().ok());
    let mut next = || numbers.next().flatten();
    let row = Row {
        self_ns: next()?,
        calls: next()?,
        steps: next()?,
        alloc_bytes: next()?,
        allocs: next()?,
        stack: if stack.is_empty() { Vec::new() } else { stack.split(SEPARATOR).map(str::to_owned).collect() },
    };
    if numbers.next().is_some() || row.stack.iter().any(String::is_empty) {
        return None;
    }
    Some(row)
}

/// ブロックの行を読む。
pub(super) fn read_block(line: &str) -> Option<BlockRow> {
    let (values, place) = line.strip_prefix("block ")?.split_once('\t')?;
    let mut fields = values.split(' ');
    let entry = u64::from_str_radix(fields.next()?.strip_prefix("0x")?, 16).ok()?;
    let mut letters = fields.next()?.chars();
    let tier = Tier::from_letter(letters.next()?)?;
    if letters.next().is_some() {
        return None;
    }
    let calls = fields.next()?.parse().ok()?;
    let steps = fields.next()?.parse().ok()?;
    let mut exits = [0u64; 6];
    let mut parts = fields.next()?.split(',');
    for slot in &mut exits {
        *slot = parts.next()?.parse().ok()?;
    }
    if parts.next().is_some() || fields.next().is_some() || place.is_empty() {
        return None;
    }
    Some(BlockRow { entry, tier, calls, steps, exits, place: place.to_owned() })
}

/// 数の行を読む。
pub(super) fn read_stat(line: &str) -> Option<(String, u64)> {
    let mut fields = line.strip_prefix("stat ")?.split(' ');
    let key = fields.next().filter(|key| !key.is_empty())?.to_owned();
    let value = fields.next()?.parse().ok()?;
    fields.next().is_none().then_some((key, value))
}

/// 実装していない import の行を読む。
pub(super) fn read_missing(line: &str) -> Option<Missing> {
    let mut fields = line.strip_prefix("missing ")?.split('\t');
    let called = match fields.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let module = fields.next().filter(|name| !name.is_empty())?.to_owned();
    let symbol = fields.next().filter(|name| !name.is_empty())?.to_owned();
    fields.next().is_none().then_some(Missing { module, symbol, called })
}

/// 空白を含まない一語にした名前 (空白・区切りを `_` にする)。
///
/// # 契約
/// - 後: 空白・`;`・タブ・改行を `_` にした名前。空なら `_` @test(any_profile_is_read_back_as_written)
#[must_use]
pub fn word(name: &str) -> String {
    clean(&name.replace(' ', "_"))
}
