//! XML のプロパティリスト。要素は `plist`・`dict`・`key`・`array`・`string`・`integer`・`real`・`true`・`false`・`date`・`data`。

use sake_ordered::BTreeMap;

use super::{Broken, Budget, DEPTH, VALUES, Value};
use crate::calendar::{self, Tm};

mod base64;
mod scan;

use scan::{Scan, Tag};

/// 2001 年 1 月 1 日の、1970 年からの秒。
use crate::foundation::time::REFERENCE;

/// 日時 `2026-12-31T23:59:59Z` の、2001 年からの秒のビット。
fn date(text: &str) -> Result<u64, Broken> {
    let text = text.strip_suffix('Z').ok_or(Broken::Shape)?;
    let (day, time) = text.split_once('T').ok_or(Broken::Shape)?;
    let mut day = day.split('-');
    let mut time = time.split(':');
    let field = |part: Option<&str>| part.and_then(|part| part.parse::<i32>().ok()).ok_or(Broken::Shape);
    let (year, month, date) = (field(day.next())?, field(day.next())?, field(day.next())?);
    let (hour, minute, second) = (field(time.next())?, field(time.next())?, field(time.next())?);
    let tm = Tm { second, minute, hour, day: date, month: month.checked_sub(1).ok_or(Broken::Shape)?, year: year.checked_sub(1900).ok_or(Broken::Shape)?, ..Tm::default() };
    let seconds = calendar::seconds(&tm).checked_sub(REFERENCE).ok_or(Broken::Large)?;
    let seconds = i32::try_from(seconds).map_err(|_| Broken::Large)?;
    Ok(f64::from(seconds).to_bits())
}

/// 整数。十進か、`0x` の十六進。
fn integer(text: &str) -> Result<i64, Broken> {
    let text = text.trim();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(&format!("{sign}{hex}"), 16).map_err(|_| Broken::Shape),
        None => text.parse().map_err(|_| Broken::Shape),
    }
}

/// 開いた要素 `tag` の値。
fn value(scan: &mut Scan<'_>, tag: &Tag, depth: usize, budget: &mut Budget) -> Result<Value, Broken> {
    budget.take()?;
    if depth >= DEPTH {
        return Err(Broken::Large);
    }
    let inner = depth.saturating_add(1);
    match tag.name.as_str() {
        "dict" => {
            let mut held = BTreeMap::new();
            while let Some(next) = scan.child(tag)? {
                if next.name != "key" {
                    return Err(Broken::Shape);
                }
                let key = scan.text(&next)?;
                let item = scan.child(tag)?.ok_or(Broken::Shape)?;
                held.insert(key, value(scan, &item, inner, budget)?);
            }
            Ok(Value::Dictionary(held))
        }
        "array" => {
            let mut items = Vec::new();
            while let Some(next) = scan.child(tag)? {
                items.push(value(scan, &next, inner, budget)?);
            }
            Ok(Value::Array(items))
        }
        "string" => scan.text(tag).map(Value::String),
        "integer" => integer(&scan.text(tag)?).map(Value::Integer),
        "real" => scan.text(tag)?.trim().parse::<f64>().map(|real| Value::Real(real.to_bits())).map_err(|_| Broken::Shape),
        "true" => scan.empty(tag).map(|()| Value::Bool(true)),
        "false" => scan.empty(tag).map(|()| Value::Bool(false)),
        "date" => date(scan.text(tag)?.trim()).map(Value::Date),
        "data" => base64::decode(&scan.text(tag)?).map(Value::Data),
        _ => Err(Broken::Shape),
    }
}

pub(super) fn parse(bytes: &[u8]) -> Result<Value, Broken> {
    let text = core::str::from_utf8(bytes).map_err(|_| Broken::Shape)?;
    let mut scan = Scan::new(text);
    let root = scan.open()?.ok_or(Broken::Shape)?;
    let mut budget = Budget(VALUES);
    let held = if root.name == "plist" {
        let inside = scan.child(&root)?.ok_or(Broken::Shape)?;
        let held = value(&mut scan, &inside, 0, &mut budget)?;
        scan.end(&root)?;
        held
    } else {
        value(&mut scan, &root, 0, &mut budget)?
    };
    scan.finish()?;
    Ok(held)
}
