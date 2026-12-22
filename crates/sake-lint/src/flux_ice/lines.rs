//! 一行だけを見て分かる、Flux が止まる形。

/// self のメソッドに self の欄の欄を渡して `?` で抜ける行 (`self.switch_to(self.procs.root)?;`)。
///
/// # 契約
/// - 後: 行が `self.名前(self.名前.名前)?;` の形なら真
#[must_use]
pub(super) fn self_field_argument(line: &str) -> bool {
    let Some(rest) = line.trim().strip_prefix("self.") else { return false };
    let Some(open) = rest.find("(self.") else { return false };
    let Some(inner) = rest.get(open.saturating_add(6)..) else { return false };
    let Some(close) = inner.strip_suffix(")?;") else { return false };
    let name = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let fields: Vec<&str> = close.split('.').collect();
    rest.get(..open).is_some_and(name) && fields.len() == 2 && fields.iter().all(|part| name(part))
}

/// `Some` の中身を型紙で選んだ真偽値を、直に欄へ書く行 (`cur.stack_based = matches!(base, Some(Reg::Esp | Reg::Ebp));`)。
///
/// # 契約
/// - 後: 行が `名前.名前 = matches!(名前, Some(` で始まるなら真
#[must_use]
pub(super) fn matched_into_field(line: &str) -> bool {
    let name = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let Some((place, rest)) = line.trim_start().split_once(" = matches!(") else { return false };
    place.contains('.') && place.split('.').all(name) && rest.split_once(", Some(").is_some_and(|(value, _)| name(value))
}

/// 行が、既に他の検査が拾う形 (`let [..., rest @ ..] = `・腕の `[..., rest @ ..] =>`) の他で、スライスの型紙の中で
/// 残りを名前に束ねるか (`x @ ..` が `[` か `,` の後にある)。
///
/// # 契約
/// - 後: 注釈でない行の `[` か `, ` の直後の名前に ` @ ..` が続き、他の二つの検査の形でなければ真
pub(super) fn rest_binding_elsewhere(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") || (code.starts_with('[') && line.contains(" @ ..]") && line.contains("=>")) {
        return false;
    }
    let bytes = line.as_bytes();
    let mut at = 0;
    while let Some(found) = line.get(at..).and_then(|rest| rest.find(" @ ..")) {
        let end = at.saturating_add(found);
        let start = line.get(..end).map_or(0, |head| head.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |i| i.saturating_add(1)));
        let before = line.get(..start).map(str::trim_end).and_then(|head| head.as_bytes().last().copied());
        if start < end && matches!(before, Some(b'[' | b',')) && bytes.get(start).is_some_and(|b| !b.is_ascii_digit()) {
            return true;
        }
        at = end.saturating_add(5);
    }
    false
}
