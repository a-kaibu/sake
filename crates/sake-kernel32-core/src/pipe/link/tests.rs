//! パイプの中身の試験: 任意の呼び出しの並びで、バイトのパイプは流れの模型と同じ答えを返し、メッセージのパイプは区切りを保つ。

use super::{Built, Done, Link, Mode, Side, Stage, Ticket, Work};
use crate::status::Status;
use proptest::prelude::*;

/// 並べた呼び出し。
#[derive(Clone, Debug)]
enum Op {
    Read(usize),
    Peek(usize),
    Write(usize),
    Flush,
    Close(Side),
    Cancel(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0usize..12).prop_map(Op::Read),
        2 => (0usize..12).prop_map(Op::Peek),
        4 => (0usize..12).prop_map(Op::Write),
        1 => Just(Op::Flush),
        1 => prop_oneof![Just(Side::Server), Just(Side::Client)].prop_map(Op::Close),
        1 => (0usize..32).prop_map(Op::Cancel),
    ]
}

/// 書かれたバイトの一つ: 値と、書いた呼び出し。
type Cell = (u8, u64);

/// 模型: クライアントからサーバーへの流れと、まだ済んでいない呼び出し (端ごとに並んだ順)。
#[derive(Default)]
struct Model {
    stream: Vec<Cell>,
    /// 待つ書き込み: 呼び出しと、書いた数。
    stalled: Option<(u64, usize)>,
    /// サーバーの呼び出し: 取り出すか (覗き見は残す)、多くとも読む数。
    reading: Vec<(u64, bool, usize)>,
    /// クライアントの呼び出し: 書くバイト (流しきるなら `None`)。
    writing: Vec<(u64, Option<Vec<u8>>)>,
    closed: bool,
}

impl Model {
    /// 一つだけ進める。どちらの端の先頭も進めなければ `None`。
    fn step(&mut self, room: usize) -> Option<(u64, Done)> {
        let stalled = self.stalled;
        if let Some((ticket, len)) = stalled {
            if self.stream.len() <= room || !self.stream.iter().any(|(_, by)| *by == ticket) {
                self.stalled = None;
                self.writing.remove(0);
                return Some((ticket, Done::Wrote(len)));
            }
        } else if let Some((ticket, bytes)) = self.writing.first().cloned() {
            match bytes {
                None if self.stream.is_empty() => {
                    self.writing.remove(0);
                    return Some((ticket, Done::Fine));
                }
                None => {}
                Some(bytes) => {
                    self.stream.extend(bytes.iter().map(|byte| (*byte, ticket)));
                    self.stalled = Some((ticket, bytes.len()));
                    // 待っている読みへは、置く前に渡る。
                    return self.read().or_else(|| self.step(room));
                }
            }
        }
        self.read()
    }

    /// 読む端の先頭を進める。
    fn read(&mut self) -> Option<(u64, Done)> {
        let (ticket, takes, most) = *self.reading.first()?;
        let held = self.stream.len();
        let seen: Vec<u8> = self.stream.iter().take(most).map(|(byte, _)| *byte).collect();
        let done = match (takes, held) {
            (_, 0) if self.closed => Done::Refused(Status::PipeBroken),
            (true, 0) => return None,
            (true, _) => {
                self.stream.drain(..seen.len());
                Done::Read(seen, false)
            }
            (false, 0) => Done::Peeked { bytes: seen, held, left: Some(0) },
            (false, _) => Done::Peeked { bytes: seen, held, left: None },
        };
        self.reading.remove(0);
        Some((ticket, done))
    }
}

/// 進められるだけ進めて、済んだものを呼び出しの順に並べる。
fn settled(model: &mut Model, room: usize) -> Vec<(u64, Done)> {
    let mut done: Vec<_> = std::iter::from_fn(|| model.step(room)).collect();
    done.sort_by_key(|(ticket, _)| *ticket);
    done
}

/// 済んだ答えを、呼び出しの順に並べる。
fn answers(link: &mut Link) -> Vec<(u64, Done)> {
    let mut done: Vec<_> = link.settle().into_iter().map(|(ticket, done)| (ticket.0, done)).collect();
    done.sort_by_key(|(ticket, _)| *ticket);
    done
}

/// つながったパイプ。
fn joined(message: bool, room: usize, mode: Mode) -> Link {
    let mut link = Link::new(Built { message, rooms: [room; 2], mode, serial: true });
    link.join(true);
    link
}

proptest! {
    /// 同期の端をつないだバイトのパイプは、流れの模型と同じ答えを返す。
    #[test]
    fn a_model_agrees(room in 1usize..16, ops in proptest::collection::vec(op(), 0..32)) {
        let mut link = joined(false, room, Mode::default());
        let mut model = Model::default();
        let mut next = 0u8;
        for (ticket, op) in (0u64..).zip(ops) {
            match op {
                Op::Read(most) | Op::Peek(most) => {
                    let takes = matches!(op, Op::Read(_));
                    link.submit(Side::Server, Ticket(ticket), if takes { Work::Read(most) } else { Work::Peek(most) });
                    model.reading.push((ticket, takes, most));
                }
                Op::Write(_) | Op::Flush if model.closed => {}
                Op::Write(len) => {
                    let bytes: Vec<u8> = std::iter::repeat_with(|| { next = next.wrapping_add(1); next }).take(len).collect();
                    link.submit(Side::Client, Ticket(ticket), Work::Write(bytes.clone()));
                    model.writing.push((ticket, Some(bytes)));
                }
                Op::Flush => {
                    link.submit(Side::Client, Ticket(ticket), Work::Flush);
                    model.writing.push((ticket, None));
                }
                // 自分の端の呼び出しが残るハンドルは閉じない (kernel32 が止める)。
                Op::Close(Side::Client) if model.writing.is_empty() && !model.closed => {
                    prop_assert!(!link.close(Side::Client));
                    model.closed = true;
                }
                Op::Close(Side::Server) if model.reading.is_empty() => {
                    prop_assert_eq!(link.close(Side::Server), model.closed);
                    // 待つ書き込みは、前に置かれたものを捨てて空いた所に収まれば済む。
                    let behind = model.stream.first().is_some_and(|(_, by)| model.stalled.is_some_and(|(ticket, len)| ticket != *by && len <= room));
                    let waits: Vec<(u64, bool, Option<Vec<u8>>)> = model.writing.iter().enumerate().map(|(at, (ticket, bytes))| (*ticket, at == 0, bytes.clone())).collect();
                    let expected: Vec<(u64, Done)> = waits.into_iter().map(|(ticket, running, bytes)| (ticket, match bytes {
                        Some(bytes) if running && behind => Done::Wrote(bytes.len()),
                        Some(_) | None if running => Done::Refused(Status::PipeBroken),
                        Some(_) => Done::Refused(Status::PipeClosing),
                        None => Done::Fine,
                    })).collect();
                    prop_assert_eq!(answers(&mut link), expected);
                    return Ok(());
                }
                Op::Close(_) => {}
                Op::Cancel(at) => {
                    let ticket = u64::try_from(at).unwrap();
                    let known = model.reading.iter().any(|(other, ..)| *other == ticket) || model.writing.iter().any(|(other, _)| *other == ticket);
                    prop_assert_eq!(link.cancel(Ticket(ticket)), known);
                    model.reading.retain(|(other, ..)| *other != ticket);
                    model.writing.retain(|(other, _)| *other != ticket);
                    if model.stalled.is_some_and(|(other, _)| other == ticket) {
                        model.stalled = None;
                        model.stream.retain(|(_, by)| *by != ticket);
                    }
                }
            }
            prop_assert_eq!(answers(&mut link), settled(&mut model, room));
            prop_assert_eq!(link.busy(Side::Server), !model.reading.is_empty());
            prop_assert_eq!(link.busy(Side::Client), !model.writing.is_empty());
            prop_assert_eq!(link.held(Side::Server), model.stream.len());
        }
    }

    /// メッセージのパイプの読みは一つのメッセージを越えず、読み残しの印を外した所がメッセージの終わりになる。待たない書き込みは全て置くか何も置かない。
    #[test]
    fn messages_keep_their_edges(room in 1usize..16, nowait: bool, ops in proptest::collection::vec(op(), 0..32)) {
        let mut link = joined(true, room, Mode { message: true, nowait: false });
        if nowait {
            link.submit(Side::Client, Ticket(1000), Work::Reshape(Mode { message: false, nowait: true }));
            prop_assert_eq!(link.settle(), vec![(Ticket(1000), Done::Fine)]);
        }
        let mut sent: Vec<Vec<u8>> = Vec::new();
        let mut got: Vec<Vec<u8>> = vec![Vec::new()];
        for (ticket, op) in (0u64..).zip(ops) {
            match op {
                Op::Read(most) => link.submit(Side::Server, Ticket(ticket), Work::Read(most)),
                Op::Write(len) => {
                    let bytes = vec![u8::try_from(ticket).unwrap(); len];
                    link.submit(Side::Client, Ticket(ticket), Work::Write(bytes.clone()));
                    if !nowait {
                        sent.push(bytes);
                    }
                }
                Op::Peek(_) | Op::Flush | Op::Close(_) | Op::Cancel(_) => {}
            }
            for (_, done) in answers(&mut link) {
                match done.clone() {
                    Done::Read(bytes, more) => {
                        got.last_mut().unwrap().extend(bytes);
                        if !more {
                            got.push(Vec::new());
                        }
                    }
                    Done::Wrote(_) => {}
                    Done::Fine | Done::Peeked { .. } | Done::Looked(_) | Done::Refused(_) | Done::Failed(_) => {
                        prop_assert!(false, "{done:?}");
                    }
                }
            }
            prop_assert!(!nowait || link.held(Side::Server) <= room);
        }
        if !nowait {
            let partial = got.pop().unwrap();
            prop_assert!(sent.starts_with(&got));
            prop_assert!(partial.is_empty() || sent.get(got.len()).is_some_and(|next| next.starts_with(&partial)));
        }
    }
}

/// 外から書く標準入力は、書かれるまで読みを待たせ、閉じた後は残りを読むと終わる。
#[test]
fn a_fed_input_waits_until_it_is_closed() {
    let mut link = Link::opened();
    link.submit(Side::Server, Ticket(0), Work::Read(8));
    assert_eq!(link.settle(), vec![]);
    link.feed(b"abc");
    assert_eq!(link.settle(), vec![(Ticket(0), Done::Read(b"abc".to_vec(), false))]);
    link.feed(b"defg");
    assert_eq!(link.unread(), 4);
    assert!(!link.close(Side::Client));
    for (ticket, done) in [(1, Done::Read(b"defg".to_vec(), false)), (2, Done::Refused(Status::PipeBroken))] {
        link.submit(Side::Server, Ticket(ticket), Work::Read(8));
        assert_eq!(link.settle(), vec![(Ticket(ticket), done)]);
    }
}

/// 標準入力のパイプは、書き終えたバイトを読むと終わる。
#[test]
fn a_finished_input_ends() {
    let mut link = Link::ended(b"abc");
    assert_eq!(link.stage(), Stage::Closing);
    link.submit(Side::Server, Ticket(0), Work::Read(8));
    link.submit(Side::Server, Ticket(1), Work::Read(8));
    assert_eq!(link.settle(), vec![(Ticket(0), Done::Read(b"abc".to_vec(), false)), (Ticket(1), Done::Refused(Status::PipeBroken))]);
}
