//! パイプの中身の試験: 任意の読み・覗き・書き・閉じ・スレッドの終わりの並びで、読んだバイトをつなげば書いたバイトの初めになり、
//! 済んでいない仕事は相手が動くまで本当に進めないものだけである。

use super::{BROKEN_PIPE, Done, Duct, NO_DATA, Side, Work};
use crate::win::threads::some_threads;
use kome::ThreadId;
use proptest::prelude::*;

/// 並べた仕事 (スレッドの番号と中身)。
#[derive(Clone, Debug)]
enum Op {
    Read(usize),
    Peek(usize),
    Write(usize),
    Flush,
    Close(Side),
    Duplicate(Side),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0usize..12).prop_map(Op::Read),
        2 => (0usize..12).prop_map(Op::Peek),
        4 => (0usize..12).prop_map(Op::Write),
        1 => Just(Op::Flush),
        1 => prop_oneof![Just(Side::Read), Just(Side::Write)].prop_map(Op::Close),
        1 => prop_oneof![Just(Side::Read), Just(Side::Write)].prop_map(Op::Duplicate),
    ]
}

/// 模型: 書かれた流れの全体と読んだ所、まだ済んでいない仕事 (端ごとに並んだ順)。
#[derive(Default)]
struct Model {
    stream: Vec<u8>,
    taken: usize,
    /// 読む端の仕事: スレッド、取り出すか (覗き見は残す)、多くとも読む数。
    reading: Vec<(ThreadId, bool, usize)>,
    /// 書く端の仕事: スレッド、置くバイト (流しきる仕事なら `None`)、待ち始めたなら流れの中の終わり。
    writing: Vec<(ThreadId, Option<Vec<u8>>, Option<usize>)>,
    closed: [bool; 2],
    /// 読む端と書く端の、初めのものの他のハンドルの数。
    copies: [u32; 2],
}

impl Model {
    /// 一つだけ進める。どちらの端の先頭も進めなければ `None`。
    fn step(&mut self, room: usize) -> Option<(ThreadId, Done)> {
        let [no_reader, no_writer] = self.closed;
        if let Some((thread, bytes, end)) = self.writing.first_mut() {
            let thread = *thread;
            let len = bytes.as_ref().map(Vec::len);
            if no_reader {
                // 待っている書き込みの始まりより前に読まれていない書き込みがあれば、それを捨てて空いた所に収まるかで決まる。
                let done = match (len, *end) {
                    (Some(_), None) => Done::Failed(NO_DATA),
                    (Some(len), Some(end)) if self.taken.saturating_add(len) < end && len <= room => Done::Wrote(len),
                    (None, None) => Done::Flushed,
                    (Some(_) | None, Some(_)) => Done::Failed(BROKEN_PIPE),
                };
                self.writing.remove(0);
                self.taken = self.stream.len();
                return Some((thread, done));
            }
            let end = *end.get_or_insert_with(|| {
                self.stream.extend(bytes.iter().flatten());
                self.stream.len()
            });
            let done = match len {
                Some(len) => (end <= self.taken.saturating_add(room)).then_some(Done::Wrote(len)),
                None => (end == self.taken).then_some(Done::Flushed),
            };
            if let Some(done) = done {
                self.writing.remove(0);
                return Some((thread, done));
            }
        }
        let (thread, takes, most) = *self.reading.first()?;
        let rest = self.stream.get(self.taken..).unwrap();
        let bytes = rest.get(..most.min(rest.len())).unwrap().to_vec();
        let done = if rest.is_empty() && no_writer {
            Done::Failed(BROKEN_PIPE)
        } else if !takes {
            Done::Peeked(bytes, rest.len())
        } else if rest.is_empty() {
            return None;
        } else {
            self.taken = self.taken.saturating_add(bytes.len());
            Done::Read(bytes)
        };
        self.reading.remove(0);
        Some((thread, done))
    }
}

/// 進められるだけ進めて、済んだものをスレッドの順に並べる。
fn settled(model: &mut Model, room: usize) -> Vec<(ThreadId, Done)> {
    let mut done: Vec<_> = std::iter::from_fn(|| model.step(room)).collect();
    done.sort_by_key(|(thread, _)| *thread);
    done
}

proptest! {
    #[test]
    fn pipes_follow_the_model(room in 1usize..16, ops in proptest::collection::vec(op(), 0..32)) {
        let threads: [ThreadId; 32] = some_threads();
        let mut duct = Duct::new(room);
        let mut model = Model::default();
        let mut next = 0u8;
        for (thread, op) in threads.into_iter().zip(ops) {
            let [no_reader, no_writer] = model.closed;
            match op {
                Op::Read(most) if !no_reader => {
                    duct.queue(thread, Work::Read(most));
                    model.reading.push((thread, true, most));
                }
                Op::Peek(most) if !no_reader => {
                    duct.queue(thread, Work::Peek(most));
                    model.reading.push((thread, false, most));
                }
                Op::Write(len) if !no_writer => {
                    let bytes: Vec<u8> = std::iter::repeat_with(|| { next = next.wrapping_add(1); next }).take(len).collect();
                    duct.queue(thread, Work::Write(bytes.clone()));
                    model.writing.push((thread, Some(bytes), None));
                }
                Op::Flush if !no_writer => {
                    duct.queue(thread, Work::Flush);
                    model.writing.push((thread, None, None));
                }
                Op::Duplicate(Side::Read) if !no_reader => {
                    duct.duplicated(Side::Read);
                    model.copies[0] = model.copies[0].saturating_add(1);
                }
                Op::Duplicate(Side::Write) if !no_writer => {
                    duct.duplicated(Side::Write);
                    model.copies[1] = model.copies[1].saturating_add(1);
                }
                Op::Close(Side::Read) if model.copies[0] > 0 => {
                    prop_assert!(!duct.close(Side::Read));
                    model.copies[0] = model.copies[0].saturating_sub(1);
                }
                Op::Close(Side::Write) if model.copies[1] > 0 => {
                    prop_assert!(!duct.close(Side::Write));
                    model.copies[1] = model.copies[1].saturating_sub(1);
                }
                // 自分の端の仕事が残るハンドルは閉じない (kernel32 が止める)。
                Op::Close(Side::Read) if !no_reader && model.reading.is_empty() => {
                    prop_assert_eq!(duct.close(Side::Read), no_writer);
                    model.closed = [true, no_writer];
                }
                Op::Close(Side::Write) if !no_writer && model.writing.is_empty() => {
                    prop_assert_eq!(duct.close(Side::Write), no_reader);
                    model.closed = [no_reader, true];
                }
                Op::Read(_) | Op::Peek(_) | Op::Write(_) | Op::Flush | Op::Close(_) | Op::Duplicate(_) => {}
            }
            let mut done = duct.settle();
            done.sort_by_key(|(thread, _)| *thread);
            prop_assert_eq!(done, settled(&mut model, room));
            prop_assert_eq!(duct.busy(Side::Read), !model.reading.is_empty());
            prop_assert_eq!(duct.busy(Side::Write), !model.writing.is_empty());
        }
    }

    #[test]
    fn a_finished_input_ends(bytes in proptest::collection::vec(any::<u8>(), 0..64), most in 1usize..16) {
        let [thread] = some_threads();
        let mut duct = Duct::ended(&bytes);
        let mut read = Vec::new();
        loop {
            duct.queue(thread, Work::Read(most));
            match duct.settle().as_slice() {
                [(_, Done::Read(part))] => read.extend_from_slice(part),
                [(_, Done::Failed(error))] => {
                    prop_assert_eq!(*error, BROKEN_PIPE);
                    break;
                }
                other => prop_assert!(false, "{:?}", other),
            }
        }
        prop_assert_eq!(read, bytes);
        prop_assert!(duct.close(Side::Read));
    }
}

#[test]
fn an_ended_thread_leaves_its_work() {
    let [a, b] = some_threads();
    let mut duct = Duct::new(4);
    duct.queue(a, Work::Read(8));
    duct.queue(b, Work::Peek(8));
    assert_eq!(duct.settle(), []);
    duct.forget(a);
    assert_eq!(duct.settle(), [(b, Done::Peeked(Vec::new(), 0))]);
    assert!(!duct.busy(Side::Read));
}
