//! 一行から、出来事を読む。

use super::*;

/// やり取り一つの行を読む。`line` は行の番号。
///
/// # 契約
/// - 拒む: 知らない種類、形の違う中身、余分な語は `line` 行目の `Format` @test(the_text_format_is_refused_line_by_line)
/// - 後: `line` の書いた行を読んだやり取り @test(any_text_is_read_or_refused)
/// - 失敗: 何も変えない @test(the_text_format_is_refused_line_by_line)
pub fn event(text: &str, line: usize) -> Result<Event, ReplayError> {
    let mut words = Words { words: text.split(' '), line };
    let event = match words.word()? {
        "open" => {
            let path = words.path()?;
            let how = words.how()?;
            let result = match words.word()? {
                "ok" => {
                    let file = FileToken(words.u64()?);
                    let existed = match words.word()? {
                        "0" => false,
                        "1" => true,
                        _ => return Err(words.bad("在ったかは 0 か 1")),
                    };
                    let len = words.u64()?;
                    let linked = match words.word()? {
                        "0" => false,
                        "1" => true,
                        _ => return Err(words.bad("リンクの印は 0 か 1")),
                    };
                    Ok(Opened { file, existed, len, linked })
                }
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Open { path: Box::new(path), how, result }
        }
        "change" => {
            let path = words.path()?;
            let change = match words.word()? {
                "mkdir" => Change::CreateDirectory,
                "mktree" => Change::CreateTree,
                "rmdir" => Change::RemoveDirectory,
                "rmfile" => Change::RemoveFile,
                _ => return Err(words.bad("mkdir か mktree か rmdir か rmfile")),
            };
            let result = match words.word()? {
                "ok" => Ok(()),
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Change { path: Box::new(path), change, result }
        }
        "relocate" => relocation::read(&mut words)?,
        "link" => {
            let existing = words.path()?;
            let name = words.path()?;
            let result = match words.word()? {
                "ok" => Ok(()),
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Link { existing: Box::new(existing), name: Box::new(name), result }
        }
        "identify" => {
            let path = words.path()?;
            let result = match words.word()? {
                "ok" => match words.word()? {
                    "dir" => Ok(None),
                    node => Ok(Some(FileIdentity {
                        node: node.parse().map_err(|_| words.bad("番号か dir"))?,
                        links: u32::try_from(words.u64()?).map_err(|_| words.bad("32 ビットの数"))?,
                    })),
                },
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Identify { path: Box::new(path), result }
        }
        "list" => listing::read(&mut words)?,
        "begin" => Event::Begin { instance: words.u64()? },
        "halted" => Event::Halted,
        "close" => Event::Close { file: FileToken(words.u64()?) },
        "submit" => {
            let ticket = words.ticket()?;
            let now = words.instant()?;
            let kind = words.word()?;
            let file = FileToken(words.u64()?);
            let offset = words.u64()?;
            let transfer = match kind {
                "read" => Transfer::Read { file, offset, len: words.u32()? },
                "write" => Transfer::Write { file, offset, data: sake::host::Payload::new(words.hex()?) },
                // 長さを変える要求は位置の欄に新しい長さを書く。
                "resize" => Transfer::Resize { file, len: offset },
                _ => return Err(words.bad("read か write か resize")),
            };
            Event::Submit { ticket, transfer: Box::new(transfer), now }
        }
        "cancel" => Event::Cancel { io: words.io()?, now: words.instant()? },
        "poll" => {
            let now = words.instant()?;
            let mut peek = Words { words: words.words.clone(), line };
            if peek.word()? == "none" {
                words.word()?;
                Event::Poll { now, finished: None }
            } else {
                let ticket = words.ticket()?;
                let outcome = words.outcome()?;
                Event::Poll { now, finished: Some(Box::new(Polled { ticket, outcome, data: words.hex()? })) }
            }
        }
        "next-ready" => Event::NextReady { ready: words.ready()? },
        "await" => Event::Await { until: words.maybe_instant()? },
        "input" => Event::Input { now: words.instant()?, event: words.input()? },
        "next-input" => {
            let mut peek = Words { words: words.words.clone(), line };
            if peek.word()? == "none" {
                words.word()?;
                Event::NextInput { at: None }
            } else {
                Event::NextInput { at: Some(words.instant()?) }
            }
        }
        "now" => Event::Now { at: words.instant()? },
        "wall" => Event::Wall { at: WallClock { utc: words.u64()?, bias: words.i32()? } },
        "sleep" => Event::Sleep { at: words.instant()? },
        "ran" => Event::Ran { work: Work { steps: words.u64()?, pixels: words.u64()? } },
        "write" => {
            let stream = match words.word()? {
                "out" => Stream::Out,
                "err" => Stream::Err,
                _ => return Err(words.bad("out か err")),
            };
            let bytes = words.hex()?;
            let result = match words.word()? {
                "ok" => Ok(Written::All),
                "unread" => Ok(Written::Unread),
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か unread か err")),
            };
            Event::Write { stream, bytes, result }
        }
        "frame" => Event::Frame(Box::new(outputs::read_frame(&mut words)?)),
        "border" => Event::Border(Box::new(outputs::read_frame(&mut words)?)),
        "sound" => Event::Sound(Box::new(outputs::read_sound(&mut words)?)),
        "page" => Event::Page(Box::new(outputs::read_page(&mut words)?)),
        _ => return Err(words.bad("知らないやり取り")),
    };
    words.end()?;
    Ok(event)
}

/// `key` で始まる行の残り。
#[flux_rs::spec(fn<I>(&mut I, &str) -> Result<(usize, &str), ReplayError>)]
pub(super) fn field<'a, I: Iterator<Item = (usize, &'a str)>>(lines: &mut I, key: &str) -> Result<(usize, &'a str), ReplayError> {
    let (at, text) = lines.next().ok_or(ReplayError::Format { line: 0, reason: "記録が途中で終わっている" })?;
    let line = at.saturating_add(1);
    let rest = text.strip_prefix(key).and_then(|rest| rest.strip_prefix(' '));
    rest.map(|rest| (line, rest)).ok_or(ReplayError::Format { line, reason: "決まった順の見出しでない" })
}
