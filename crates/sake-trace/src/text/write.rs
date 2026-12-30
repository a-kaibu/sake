//! 記録を文字にする。

use super::*;

/// `slot.generation.issuer` の語。
pub(super) fn io(key: IoKey) -> String {
    format!("{}.{}.{}", key.slot, key.generation, key.issuer)
}

/// 失敗ごとに異なる名前 (not-found, path-not-found, access-denied, is-directory, already-exists, not-empty, not-directory, failed)。
pub(super) const fn error(error: StorageError) -> &'static str {
    match error {
        StorageError::NotFound => "not-found",
        StorageError::PathNotFound => "path-not-found",
        StorageError::AccessDenied => "access-denied",
        StorageError::IsDirectory => "is-directory",
        StorageError::AlreadyExists => "already-exists",
        StorageError::NotEmpty => "not-empty",
        StorageError::NotDirectory => "not-directory",
        StorageError::Failed => "failed",
    }
}

/// 部分が無ければ `.`、そうでなければ部分ごとの WTF-8 の 16 進を `/` でつないだ語。
pub(super) fn path(path: &HostPath) -> String {
    if path.parts().is_empty() {
        return ".".to_owned();
    }
    path.parts().iter().map(|part| hex(part.as_bytes())).collect::<Vec<_>>().join("/")
}

/// 変更ごとに異なる名前 (mkdir, mktree, rmdir, rmfile)。
pub(super) const fn change(change: Change) -> &'static str {
    match change {
        Change::CreateDirectory => "mkdir",
        Change::CreateTree => "mktree",
        Change::RemoveDirectory => "rmdir",
        Change::RemoveFile => "rmfile",
    }
}

/// 読む・書く・切り詰めるの印 (r/w/t、無ければ -) 3 文字と作り方の名前。
pub(super) fn how(how: OpenHow) -> String {
    let flag = |on: bool, name: char| if on { name } else { '-' };
    let create = match how.create {
        Create::Never => "never",
        Create::IfMissing => "if-missing",
        Create::New => "new",
    };
    format!("{}{}{} {create}", flag(how.read, 'r'), flag(how.write, 'w'), flag(how.truncate, 't'))
}

/// 結果の名前 (done, failed と失敗の番号, cancelled) と転送した量。
pub(super) fn outcome(outcome: IoOutcome) -> String {
    match outcome {
        IoOutcome::Done { transferred } => format!("done {transferred}"),
        IoOutcome::Failed { error, transferred } => format!("failed {} {transferred}", error.get()),
        IoOutcome::Cancelled { transferred } => format!("cancelled {transferred}"),
    }
}

/// 押していれば `down`、離していれば `up`。
pub(super) const fn press(down: bool) -> &'static str {
    if down { "down" } else { "up" }
}

/// ボタンの名前 (left, right, middle)。
pub(super) const fn button(button: Button) -> &'static str {
    match button {
        Button::Left => "left",
        Button::Right => "right",
        Button::Middle => "middle",
    }
}

/// 入力の種類の名前と、その中身を空白で区切った語の列 (IME の文字列は 16 進)。
pub(super) fn input(event: &InputEvent) -> String {
    match event {
        InputEvent::Move { x, y } => format!("move {x} {y}"),
        InputEvent::Button { button: b, down } => format!("button {} {}", button(*b), press(*down)),
        InputEvent::Wheel { delta } => format!("wheel {delta}"),
        InputEvent::Key { vk, scan, down } => format!("key {} {} {} {}", vk.0, scan.code, if scan.extended { "e" } else { "-" }, press(*down)),
        InputEvent::Text { unit, down } => format!("text {unit} {}", press(*down)),
        InputEvent::Focus { focused } => format!("focus {}", if *focused { "in" } else { "out" }),
        InputEvent::Ime(Ime::Start) => "ime start".to_owned(),
        InputEvent::Ime(Ime::Compose { text }) => format!("ime compose {}", hex(text.as_bytes())),
        InputEvent::Ime(Ime::Commit { text }) => format!("ime commit {}", hex(text.as_bytes())),
        InputEvent::Ime(Ime::End) => "ime end".to_owned(),
        InputEvent::Restore => "restore".to_owned(),
    }
}

/// やり取り一つの行。
///
/// # 契約
/// - 後: やり取りの種類の名前と中身を空白で区切った一行。`event` で読むと同じやり取りに戻る @test(any_text_is_read_or_refused)
#[must_use]
pub fn line(event: &Event) -> String {
    match event {
        Event::Begin { instance } => format!("begin {instance}"),
        Event::Halted => "halted".to_owned(),
        Event::Open { path: p, how: h, result: Ok(opened) } => {
            format!("open {} {} ok {} {} {} {}", path(p), how(*h), opened.file.0, u8::from(opened.existed), opened.len, u8::from(opened.linked))
        }
        Event::Open { path: p, how: h, result: Err(e) } => format!("open {} {} err {}", path(p), how(*h), error(*e)),
        Event::Change { path: p, change: c, result } => match result {
            Ok(()) => format!("change {} {} ok", path(p), change(*c)),
            Err(e) => format!("change {} {} err {}", path(p), change(*c), error(*e)),
        },
        Event::Relocate { from, to, how, result } => relocation::line(&path(from), &path(to), *how, result),
        Event::Link { existing, name, result } => match result {
            Ok(()) => format!("link {} {} ok", path(existing), path(name)),
            Err(e) => format!("link {} {} err {}", path(existing), path(name), error(*e)),
        },
        Event::Identify { path: p, result } => match result {
            Ok(Some(found)) => format!("identify {} ok {} {}", path(p), found.node, found.links),
            Ok(None) => format!("identify {} ok dir", path(p)),
            Err(e) => format!("identify {} err {}", path(p), error(*e)),
        },
        Event::List { path: p, result } => listing::line(&path(p), result),
        Event::Close { file } => format!("close {}", file.0),
        Event::Submit { ticket, transfer: Transfer::Read { file, offset, len }, now } => {
            format!("submit {} {} {} read {} {offset} {len}", io(ticket.io), ticket.part, now.nanos(), file.0)
        }
        Event::Submit { ticket, transfer: Transfer::Write { file, offset, data }, now } => {
            format!("submit {} {} {} write {} {offset} {}", io(ticket.io), ticket.part, now.nanos(), file.0, hex(data.bytes()))
        }
        Event::Submit { ticket, transfer: Transfer::Resize { file, len }, now } => {
            format!("submit {} {} {} resize {} {len}", io(ticket.io), ticket.part, now.nanos(), file.0)
        }
        Event::Cancel { io: key, now } => format!("cancel {} {}", io(*key), now.nanos()),
        Event::Poll { now, finished: None } => format!("poll {} none", now.nanos()),
        Event::Poll { now, finished: Some(polled) } => format!(
            "poll {} {} {} {} {}",
            now.nanos(),
            io(polled.ticket.io),
            polled.ticket.part,
            outcome(polled.outcome),
            hex(&polled.data)
        ),
        Event::NextReady { ready: Ready::Idle } => "next-ready none".to_owned(),
        Event::NextReady { ready: Ready::Pending } => "next-ready pending".to_owned(),
        Event::NextReady { ready: Ready::At(at) } => format!("next-ready {}", at.nanos()),
        Event::Await { until: None } => "await none".to_owned(),
        Event::Await { until: Some(at) } => format!("await {}", at.nanos()),
        Event::Now { at } => format!("now {}", at.nanos()),
        Event::Wall { at } => format!("wall {} {}", at.utc, at.bias),
        Event::Sleep { at } => format!("sleep {}", at.nanos()),
        Event::Ran { work } => format!("ran {} {}", work.steps, work.pixels),
        Event::Input { now, event: None } => format!("input {} none", now.nanos()),
        Event::Input { now, event: Some(event) } => format!("input {} {}", now.nanos(), input(event)),
        Event::NextInput { at: None } => "next-input none".to_owned(),
        Event::NextInput { at: Some(at) } => format!("next-input {}", at.nanos()),
        Event::Write { stream, bytes, result } => {
            let stream = match stream {
                Stream::Out => "out",
                Stream::Err => "err",
            };
            match result {
                Ok(Written::All) => format!("write {stream} {} ok", hex(bytes)),
                Ok(Written::Unread) => format!("write {stream} {} unread", hex(bytes)),
                Err(e) => format!("write {stream} {} err {}", hex(bytes), error(*e)),
            }
        }
        Event::Frame(key) => outputs::frame(key),
        Event::Border(key) => outputs::border(key),
        Event::Sound(key) => outputs::sound(key),
        Event::Page(key) => outputs::page(key),
    }
}
