//! 作るソースの整数の書き方: 5 桁以上の整数に桁の区切り `_` を入れる (clippy の `unreadable_literal`)。
//!
//! build スクリプトが `OUT_DIR` に書く表は `include!` で製品のコードになるので、手で書くコードと同じ
//! clippy の規則を通す。表ごとに書き方を直さず、書き出す前に [`readable`] を一度通す。

/// `code` の中の、文字列・文字・註釈の外にある 5 桁以上の整数の字句に区切りを入れた写し。
/// 16 進 (`0x`) は下から 4 桁ごと、10 進は下から 3 桁ごと。型の接尾辞 (`u32` など) はそのまま残す。
///
/// # 契約
/// - 後: 字句の値と型は変わらず、5 桁以上の整数の字句だけが区切られる
pub fn readable(code: &str) -> String {
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(code.len());
    let mut at = 0usize;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'"' => at = copy_quoted(code, at, b'"', &mut out),
            b'/' if bytes.get(at.saturating_add(1)) == Some(&b'/') => {
                let end = code.get(at..).and_then(|rest| rest.find('\n')).map_or(code.len(), |end| at.saturating_add(end));
                out.push_str(code.get(at..end).unwrap_or(""));
                at = end;
            }
            b'0'..=b'9' if !at.checked_sub(1).and_then(|before| bytes.get(before)).is_some_and(|before| before.is_ascii_alphanumeric() || *before == b'_') => {
                at = copy_number(code, at, &mut out);
            }
            _ => {
                let width = code.get(at..).and_then(|rest| rest.chars().next()).map_or(1, char::len_utf8);
                out.push_str(code.get(at..at.saturating_add(width)).unwrap_or(""));
                at = at.saturating_add(width);
            }
        }
    }
    out
}

/// `at` の引用符から閉じる引用符までを写し、次の位置を返す (`\` の後の一字は飛ばす)。
fn copy_quoted(code: &str, at: usize, quote: u8, out: &mut String) -> usize {
    let bytes = code.as_bytes();
    let mut end = at.saturating_add(1);
    while let Some(&byte) = bytes.get(end) {
        end = end.saturating_add(if byte == b'\\' { 2 } else { 1 });
        if byte == quote {
            break;
        }
    }
    let end = end.min(code.len());
    out.push_str(code.get(at..end).unwrap_or(""));
    end
}

/// `at` から始まる整数の字句を区切って写し、次の位置を返す。
fn copy_number(code: &str, at: usize, out: &mut String) -> usize {
    let rest = code.get(at..).unwrap_or("");
    let (prefix, radix_digits, group): (&str, fn(u8) -> bool, usize) = if rest.starts_with("0x") || rest.starts_with("0X") {
        (rest.get(..2).unwrap_or(""), |byte: u8| byte.is_ascii_hexdigit() || byte == b'_', 4)
    } else {
        ("", |byte: u8| byte.is_ascii_digit() || byte == b'_', 3)
    };
    let body = rest.get(prefix.len()..).unwrap_or("");
    let length = body.bytes().take_while(|&byte| radix_digits(byte)).count();
    let digits: String = body.get(..length).unwrap_or("").chars().filter(|&c| c != '_').collect();
    out.push_str(prefix);
    if digits.len() > 4 {
        let first = match digits.len().checked_rem(group).unwrap_or(0) {
            0 => group,
            first => first,
        };
        out.push_str(digits.get(..first).unwrap_or(""));
        let mut from = first;
        while from < digits.len() {
            out.push('_');
            out.push_str(digits.get(from..from.saturating_add(group)).unwrap_or(""));
            from = from.saturating_add(group);
        }
    } else {
        out.push_str(&digits);
    }
    at.saturating_add(prefix.len()).saturating_add(length)
}
