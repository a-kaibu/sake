//! 段階のある JPEG の区切りを終わりの印まで読み、走査を集める。

use super::super::{Head, Stop, Table, framed, marked, segment, span, tabled};

/// 走査の一つ。
pub(super) struct Scan {
    /// 符号の始まり。
    pub(super) start: u64,
    /// 部品の番号と交流の表の番号。
    pub(super) parts: Vec<(u8, usize)>,
    /// 係数の始まりと終わり。
    pub(super) band: (u8, u8),
    /// 前の走査の下の桁を詰めるか。
    pub(super) refines: bool,
    /// この走査の交流の表。
    pub(super) runs: [Table; 4],
}

/// ファイルの全体。
pub(super) struct Whole {
    pub(super) head: Head,
    /// 部品の番号と細かさ。
    pub(super) parts: Vec<(u8, u8)>,
    pub(super) scans: Vec<Scan>,
}

/// 終わりの印までの走査を集める。段階の無い絵は `None`。
pub(super) fn whole(data: &[u8]) -> Result<Option<Whole>, Stop> {
    let (mut head, mut parts, mut scans) = (Head::default(), Vec::new(), Vec::new());
    let (mut progressive, mut restarts) = (false, false);
    let mut at = 2_usize;
    loop {
        let marker = marked(data, at)?;
        if marker == 0xd9 {
            // 再開の印のある段階のある絵は測っていない。
            if progressive && restarts {
                return Err(Stop::Unmeasured);
            }
            return Ok(progressive.then_some(Whole { head, parts, scans }));
        }
        let (body, next) = segment(data, at)?;
        at = next;
        match marker {
            0xc2 => {
                parts = framed(&mut head, body)?;
                progressive = true;
            }
            0xc4 => tabled(&mut head, body)?,
            0xdd => restarts = body != [0, 0],
            0xda => {
                scans.push(scan(&head, body, at)?);
                at = skipped(data, at)?;
            }
            0xdb | 0xe0..=0xef | 0xfe => {}
            // 段階の無い絵の見出し (C0・C1) と他の区切りの絵は、ここでは読まない。
            _ => return Ok(None),
        }
    }
}

/// 走査の見出し `body` の走査。`start` は符号の始まり。
fn scan(head: &Head, body: &[u8], start: usize) -> Result<Scan, Stop> {
    let (&count, rest) = body.split_first().ok_or(Stop::Unmeasured)?;
    let chosen = rest.as_chunks::<2>().0;
    let count = usize::from(count);
    let parts: Vec<(u8, usize)> = chosen.iter().take(count).map(|&[id, tables]| (id, usize::from(tables & 15))).collect();
    let after = count.checked_mul(2).and_then(|used| rest.get(used..)).ok_or(Stop::Unmeasured)?;
    let &[from, to, approximation] = after else { return Err(Stop::Unmeasured) };
    let start = u64::try_from(start).map_err(|_| Stop::Unmeasured)?;
    Ok(Scan { start, parts, band: (from, to), refines: approximation >> 4 != 0, runs: head.runs.clone() })
}

/// `from` からの符号の次の印の位置。
fn skipped(data: &[u8], from: usize) -> Result<usize, Stop> {
    let mut at = from;
    loop {
        let &[first, second] = span(data, at, 2)? else { return Err(Stop::More) };
        if first == 0xff && !matches!(second, 0 | 0xd0..=0xd7 | 0xff) {
            return Ok(at);
        }
        at = at.saturating_add(1);
    }
}
