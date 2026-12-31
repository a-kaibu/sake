//! `{{x, y}, {width, height}}` と `{width, height}` の文字列を読む。

use crate::interface::Rect;
use crate::read::Unread;

fn numbers(text: &str) -> Result<Vec<f64>, Unread> {
    let mut numbers = Vec::new();
    for part in text.split(['{', '}', ',', ' ']) {
        if part.is_empty() {
            continue;
        }
        match part.parse::<f64>() {
            Ok(number) if number.is_finite() => numbers.push(number),
            _ => return Err(Unread::Frame(text.to_owned())),
        }
    }
    Ok(numbers)
}

/// 位置と大きさ、または大きさだけ (位置は原点) の文字列。
pub(crate) fn rect(text: &str) -> Result<Rect, Unread> {
    match numbers(text)?.as_slice() {
        [x, y, width, height] => Ok(Rect { x: *x, y: *y, width: *width, height: *height }),
        [width, height] => Ok(Rect { x: 0.0, y: 0.0, width: *width, height: *height }),
        _ => Err(Unread::Frame(text.to_owned())),
    }
}
