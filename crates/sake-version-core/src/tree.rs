//! VERSIONINFO の資源 (`VS_VERSIONINFO` の木) の読み取り。
//!
//! 節は wLength・wValueLength・wType、UTF-16 の名前と 0、4 の倍数の位置の値、4 の倍数の位置の子の列。

/// 木の節の見出し (wLength・wValueLength・wType) のバイト数。
const HEADER: usize = 6;
/// 文字の値の節の wType。
const TEXT: u16 = 1;

/// 節の見出し・名前・値が、木か親の節の外にはみ出す木。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrokenTree;

/// 版の情報の木の中で見つけた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value {
    /// 木の先頭からの値の位置。
    pub at: usize,
    /// wValueLength (二進はバイト数、文字は終わりの 0 を含む文字数)。
    pub len: u16,
    /// 文字の値か。
    pub text: bool,
}

/// 木の根の節の wLength。
///
/// # 契約
/// - 拒む: 見出しが `tree` の外なら `None`
/// - 後: 根の節の wLength @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[must_use]
pub fn node_len(tree: &[u8]) -> Option<usize> {
    u16_at(tree, 0).map(usize::from)
}

/// 位置 `at` の u16。
///
/// # 契約
/// - 拒む: `tree` の外なら `None`
/// - 後: 位置 `at` からの 2 バイトの小さい方を先にした値 @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn u16_at(tree: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*tree.get(at)?, *tree.get(at.checked_add(1)?)?]))
}

/// 4 の倍数へ切り上げる。
///
/// # 契約
/// - 拒む: あふれれば `None`
/// - 後: `at` 以上の最小の 4 の倍数 @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
pub fn align4(at: usize) -> Option<usize> {
    Some(at.checked_add(3)? & !3)
}

/// 位置 `at` の節の、名前 (UTF-16)、値、子の始まりと終わり。
struct Node {
    key: Vec<u16>,
    value: Value,
    children: usize,
    end: usize,
}

/// 位置 `at` の節を読む。
///
/// # 契約
/// - 拒む: 見出し・名前・値・節が `tree` の外か `limit` の外なら `None`
/// - 後: 名前、値の位置と長さ、子の始まり (値の後を 4 の倍数へ) と節の終わり @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn node(tree: &[u8], at: usize, limit: usize) -> Option<Node> {
    let len = usize::from(u16_at(tree, at)?);
    let value_len = u16_at(tree, at.checked_add(2)?)?;
    let text = u16_at(tree, at.checked_add(4)?)? == TEXT;
    let end = at.checked_add(len)?;
    if len < HEADER || end > limit {
        return None;
    }
    let mut cursor = at.checked_add(HEADER)?;
    let mut key = Vec::new();
    loop {
        let unit = u16_at(tree, cursor)?;
        cursor = cursor.checked_add(2)?;
        if unit == 0 {
            break;
        }
        key.push(unit);
    }
    let value_at = align4(cursor)?;
    let bytes = if text { usize::from(value_len).checked_mul(2)? } else { usize::from(value_len) };
    let value_end = value_at.checked_add(bytes)?;
    if value_end > end {
        return None;
    }
    let children = align4(value_end)?.min(end);
    Some(Node { key, value: Value { at: value_at, len: value_len, text }, children, end })
}

/// 版の情報の木 `tree` の道筋 `path` (`\` で区切った ASCII の名前の列) の値。
///
/// # 契約
/// - 拒む: 名前の無い道筋、壊れた木は [`BrokenTree`]
/// - 後: 根から、各々の名前と大文字と小文字を区別せずに等しい最初の子を辿った節の値。無ければ `Ok(None)` @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn find(tree: &[u8], path: &[u8]) -> Result<Option<Value>, BrokenTree> {
    let mut current = node(tree, 0, tree.len()).ok_or(BrokenTree)?;
    for part in path.split(|byte| *byte == b'\\') {
        if part.is_empty() {
            continue;
        }
        let mut cursor = current.children;
        let mut next = None;
        while cursor < current.end {
            let child = node(tree, cursor, current.end).ok_or(BrokenTree)?;
            let same = child.key.len() == part.len()
                && child.key.iter().zip(part).all(|(unit, byte)| u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(byte)));
            cursor = align4(child.end).ok_or(BrokenTree)?;
            if same {
                next = Some(child);
                break;
            }
        }
        match next {
            Some(child) => current = child,
            None => return Ok(None),
        }
    }
    Ok(Some(current.value))
}

/// 道筋 `path` を辿ると、名前を根の子の名前と比べるか。
///
/// # 契約
/// - 後: 根に子があり、道筋に空でない名前があれば真
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[must_use]
pub fn compares(tree: &[u8], path: &[u8]) -> bool {
    node(tree, 0, tree.len()).is_some_and(|root| root.children < root.end) && path.iter().any(|byte| *byte != b'\\')
}

/// 文字の値 `found` の ANSI の写し (ASCII だけの値はどのコードページでも同じバイト)。
///
/// # 契約
/// - 前: `found` は `tree` の文字の値 @caller
/// - 拒む: 空、ASCII でない文字、終わりの 0 で終わらない値は `None`
/// - 後: 各々の文字の下位のバイト (終わりの 0 を含む) @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[must_use]
pub fn ansi_text(tree: &[u8], found: Value) -> Option<Vec<u8>> {
    let units = usize::from(found.len);
    let bytes = tree.get(found.at..found.at.checked_add(units.checked_mul(2)?)?)?;
    let text: Vec<u8> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).map(u8::try_from).collect::<Result<_, _>>().ok()?;
    match text.split_last() {
        Some((&0, rest)) if rest.iter().all(|byte| *byte != 0 && byte.is_ascii()) => Some(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
