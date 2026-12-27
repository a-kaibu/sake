//! `realpath` の道のたどり方。区切りごとに呼ぶ側に何があるかを聞き、置き場所に書かれた綴りで繋ぐ。

/// たどるシンボリックリンクの数の上限 (`MAXSYMLINKS`)。
const LINKS: usize = 32;

/// 道の途中で見たもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// リンクでないものの、名前の綴り。
    Entry(Vec<u8>),
    /// シンボリックリンクと、その指す道。
    Link(Vec<u8>),
}

/// たどれなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why<E> {
    /// 道が空。
    Empty,
    /// リンクが多すぎる。
    Loop,
    /// 呼ぶ側が見られなかった (ディレクトリでないものの下の名前を含む)。
    Look(E),
}

/// たどれなかった所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Astray<E> {
    /// 着いた所までの道 (macOS は呼んだ側の入れ物に残す)。
    pub reached: Vec<u8>,
    /// 理由。
    pub why: Why<E>,
}

/// `base` の下の `name`。
fn joined(base: &[u8], name: &[u8]) -> Vec<u8> {
    let base = if base == b"/" { &[][..] } else { base };
    [base, b"/", name].concat()
}

/// `path` の区切りを、初めのものが末尾に来るように `rest` に積む。
fn stack(path: &[u8], rest: &mut Vec<Vec<u8>>) {
    let mut parts = vec![Vec::new()];
    for &byte in path {
        match parts.last_mut() {
            Some(part) if byte != b'/' => part.push(byte),
            Some(_) | None => parts.push(Vec::new()),
        }
    }
    while let Some(part) = parts.pop() {
        rest.push(part);
    }
}

/// `path` の、リンクと `.`・`..` を含まない絶対の道。相対の道は `current` から。macOS はファイルの後ろの `/`・`.`・`..` を
/// 断らず、ファイルの下の名前を聞いて初めて失敗する。
///
/// # 契約
/// - 拒む: 空の道、見られなかったもの、多すぎるリンクは `Astray` @test(walking_ends_on_a_plain_path)
/// - 後: `/` で始まり、空の区切りも `.` も `..` も無い @test(walking_ends_on_a_plain_path)
pub fn walk<E>(path: &[u8], current: &[u8], mut look: impl FnMut(&[u8]) -> Result<Seen, E>) -> Result<Vec<u8>, Astray<E>> {
    if path.is_empty() {
        return Err(Astray { reached: Vec::new(), why: Why::Empty });
    }
    let mut done = if path.starts_with(b"/") { b"/".to_vec() } else { current.to_vec() };
    let mut rest = Vec::new();
    stack(path, &mut rest);
    let mut links = 0_usize;
    while let Some(name) = rest.pop() {
        match name.as_slice() {
            b"" | b"." => {}
            b".." => {
                while let Some(byte) = done.pop() {
                    if byte == b'/' {
                        break;
                    }
                }
                if done.is_empty() {
                    done.push(b'/');
                }
            }
            _ => {
                let next = joined(&done, &name);
                match look(&next) {
                    Ok(Seen::Entry(spelled)) => done = joined(&done, &spelled),
                    Ok(Seen::Link(target)) => {
                        links = links.saturating_add(1);
                        if links > LINKS {
                            return Err(Astray { reached: next, why: Why::Loop });
                        }
                        if target.starts_with(b"/") {
                            done = b"/".to_vec();
                        }
                        stack(&target, &mut rest);
                    }
                    Err(why) => return Err(Astray { reached: next, why: Why::Look(why) }),
                }
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests;
