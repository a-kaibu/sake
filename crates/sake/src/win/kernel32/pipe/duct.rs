//! 名前の無いパイプの中身: 書いて読まれていないバイト、二つの端の数、済んでいない読み書き。
//!
//! 読み書きは一度端の列に並べ、[`Duct::settle`] が進められるだけ進める。同じ端の読み書きは同期のハンドルなので、並んだ順に一つずつ
//! 済む。待っているスレッドと呼んだばかりのスレッドの答えを、同じ一つの規則で決めるため。

use std::collections::VecDeque;

use kome::ThreadId;

use crate::win::error::WinError;

/// パイプの端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 読む端。
    Read,
    /// 書く端。
    Write,
}

/// 端に並べる仕事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// `usize` バイトまで読む (読む端)。
    Read(usize),
    /// `usize` バイトまで、取り出さずに見る (読む端)。
    Peek(usize),
    /// 書く (書く端)。
    Write(Vec<u8>),
    /// 書いたものが全て読まれるのを待つ (書く端)。
    Flush,
}

/// 済んだ仕事の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// 読んだバイト。
    Read(Vec<u8>),
    /// 見たバイトと、読める全体の数。
    Peeked(Vec<u8>, usize),
    /// 書いたバイト数。
    Wrote(usize),
    /// 書いたものが全て読まれた。
    Flushed,
    /// 失敗。
    Failed(WinError),
}

/// 並んでいる読む端の仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// 読む。
    Read(usize),
    /// 見る。
    Peek(usize),
}

/// 並んでいる書く端の仕事。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Writing {
    /// まだ置いていないバイト。
    Fresh(Vec<u8>),
    /// 全て置いたが、置ける量に収まるまで読まれるのを待つ (書いたバイト数)。
    Placed(usize),
    /// 全て読まれるのを待つ (真なら、待ち始めた)。
    Flush(bool),
}

/// 一つのパイプ。
#[derive(Debug)]
pub struct Duct {
    /// 書く側を待たせずに置ける量。
    room: usize,
    /// 書いて読まれていないバイト。
    bytes: VecDeque<u8>,
    /// 読む端のハンドルの数。
    readers: u32,
    /// 書く端のハンドルの数。
    writers: u32,
    /// 読む端の済んでいない仕事 (並んだ順)。
    reading: VecDeque<(ThreadId, Reading)>,
    /// 書く端の済んでいない仕事 (並んだ順)。
    writing: VecDeque<(ThreadId, Writing)>,
}

/// 読む端を閉じたパイプへ書いた (ERROR_NO_DATA)。
pub const NO_DATA: WinError = WinError::code::<232>();
/// 相手の端が閉じた (ERROR_BROKEN_PIPE)。
pub const BROKEN_PIPE: WinError = WinError::code::<109>();

impl Duct {
    /// 両方の端が一つずつ開いた空のパイプ。`room` は書く側を待たせずに置ける量。
    ///
    /// # 契約
    /// - 後: 空で、済んでいない仕事が無い @test(pipes_follow_the_model)
    ///
    /// 篩型で絞らない: 量はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(usize) -> Self)]
    #[must_use]
    pub const fn new(room: usize) -> Self {
        Self { room, bytes: VecDeque::new(), readers: 1, writers: 1, reading: VecDeque::new(), writing: VecDeque::new() }
    }

    /// `bytes` を書き終えて書く端を閉じたパイプ (`sake run` の標準入力)。
    ///
    /// # 契約
    /// - 後: `bytes` を読み終えると相手の端が閉じている @test(a_finished_input_ends)
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    #[must_use]
    pub fn ended(bytes: &[u8]) -> Self {
        Self { room: bytes.len(), bytes: bytes.iter().copied().collect(), readers: 1, writers: 0, reading: VecDeque::new(), writing: VecDeque::new() }
    }

    /// スレッド `thread` の仕事を、その端の列の終わりに並べる。
    ///
    /// # 契約
    /// - 後: 仕事の端の列の終わりに並ぶ (進めるのは [`Duct::settle`]) @test(pipes_follow_the_model)
    /// - 変える: self
    pub fn queue(&mut self, thread: ThreadId, work: Work) {
        match work {
            Work::Read(most) => self.reading.push_back((thread, Reading::Read(most))),
            Work::Peek(most) => self.reading.push_back((thread, Reading::Peek(most))),
            Work::Write(bytes) => self.writing.push_back((thread, Writing::Fresh(bytes))),
            Work::Flush => self.writing.push_back((thread, Writing::Flush(false))),
        }
    }

    /// 並んでいる仕事を進められるだけ進め、済んだものを済んだ順に返す。
    ///
    /// # 契約
    /// - 後: どちらの列の先頭も、相手が動くまで進まない @test(pipes_follow_the_model)
    /// - 変える: self
    pub fn settle(&mut self) -> Vec<(ThreadId, Done)> {
        let mut done = Vec::new();
        loop {
            let wrote = self.write_step();
            let read = self.read_step();
            if wrote.is_none() && read.is_none() {
                return done;
            }
            done.extend(wrote);
            done.extend(read);
        }
    }

    /// 書く端の列の先頭を進める。
    ///
    /// 読む端が閉じると、置いてあるバイトは書いた順に捨てられる。先頭の書き込みの番が来たときに、残りが置ける量に収まれば、それは
    /// 済んだ書き込みになる。
    ///
    /// # 契約
    /// - 拒む: 列が空か、読まれるのを待つなら `None`
    /// - 後: 書き込みは、先頭のバイトを置き、置ける量に収まれば列から外して書いたバイト数を返す。流しきる仕事は、置いたバイトが無くなれば済む。読む端が無ければ、待っていない書き込みは ERROR_NO_DATA、待っていた書き込みは前に別の書き込みが残っていて自分が置ける量に収まれば成功、他は ERROR_BROKEN_PIPE、待っていない流しきる仕事は成功、待っていたものは ERROR_BROKEN_PIPE で済み、置いたバイトを捨てる @test(pipes_follow_the_model)
    /// - 変える: self.bytes, self.writing
    fn write_step(&mut self) -> Option<(ThreadId, Done)> {
        let (thread, writing) = self.writing.front_mut()?;
        let thread = *thread;
        let done = if self.readers == 0 {
            let done = match writing {
                Writing::Fresh(_) => Done::Failed(NO_DATA),
                Writing::Placed(count) if self.bytes.len() > *count && *count <= self.room => Done::Wrote(*count),
                Writing::Flush(false) => Done::Flushed,
                Writing::Placed(_) | Writing::Flush(true) => Done::Failed(BROKEN_PIPE),
            };
            self.bytes.clear();
            done
        } else {
            if let Writing::Fresh(fresh) = writing {
                self.bytes.extend(fresh.iter());
                *writing = Writing::Placed(fresh.len());
            }
            match writing {
                Writing::Placed(count) if self.bytes.len() <= self.room => Done::Wrote(*count),
                Writing::Flush(_) if self.bytes.is_empty() => Done::Flushed,
                Writing::Flush(waited) => {
                    *waited = true;
                    return None;
                }
                Writing::Fresh(_) | Writing::Placed(_) => return None,
            }
        };
        self.writing.pop_front();
        Some((thread, done))
    }

    /// 読む端の列の先頭を進める。
    ///
    /// # 契約
    /// - 拒む: 列が空か、読むものが書かれるのを待つなら `None`
    /// - 後: 読むなら置いてあるバイトの先頭を取り出し、見るなら写して、列から外して返す。何も置いて無く書く端も無ければ ERROR_BROKEN_PIPE で済む @test(pipes_follow_the_model)
    /// - 変える: self.bytes, self.reading
    fn read_step(&mut self) -> Option<(ThreadId, Done)> {
        let &(thread, reading) = self.reading.front()?;
        let held = self.bytes.len();
        let done = match reading {
            Reading::Read(_) | Reading::Peek(_) if held == 0 && self.writers == 0 => Done::Failed(BROKEN_PIPE),
            Reading::Read(_) if held == 0 => return None,
            Reading::Read(most) => Done::Read(self.bytes.drain(..most.min(held)).collect()),
            Reading::Peek(most) => Done::Peeked(self.bytes.iter().take(most).copied().collect(), held),
        };
        self.reading.pop_front();
        Some((thread, done))
    }

    /// 読まれていないバイトの数。
    ///
    /// # 契約
    /// - 後: 置いてあるバイトの数 @test(pipes_follow_the_model)
    ///
    /// 篩型で絞らない: 並びの長さは Flux の篩型に無い
    #[flux_rs::spec(fn(&Duct) -> usize)]
    #[must_use]
    pub fn held(&self) -> usize {
        self.bytes.len()
    }

    /// 読む端が閉じているか。
    ///
    /// # 契約
    /// - 後: 読む端のハンドルが無いか @test(pipes_follow_the_model)
    #[must_use]
    pub const fn abandoned(&self) -> bool {
        self.readers == 0
    }

    /// `side` の端のハンドルを一つ写した。
    ///
    /// # 契約
    /// - 後: その端のハンドルの数を一つ増やす @test(pipes_follow_the_model)
    /// - 変える: self.readers, self.writers
    pub const fn duplicated(&mut self, side: Side) {
        let handles = match side {
            Side::Read => &mut self.readers,
            Side::Write => &mut self.writers,
        };
        *handles = handles.saturating_add(1);
    }

    /// `side` の端のハンドルを一つ閉じる。
    ///
    /// # 契約
    /// - 後: その端のハンドルの数を一つ減らし、両方の端が無くなったかを返す @test(pipes_follow_the_model)
    /// - 変える: self.readers, self.writers
    pub const fn close(&mut self, side: Side) -> bool {
        let handles = match side {
            Side::Read => &mut self.readers,
            Side::Write => &mut self.writers,
        };
        *handles = handles.saturating_sub(1);
        self.readers == 0 && self.writers == 0
    }

    /// `side` の端に済んでいない仕事があるか (同じ同期のハンドルの他の使い方は、それが済むまで待つ)。
    ///
    /// # 契約
    /// - 後: その端の列が空でないか @test(pipes_follow_the_model)
    #[must_use]
    pub fn busy(&self, side: Side) -> bool {
        match side {
            Side::Read => !self.reading.is_empty(),
            Side::Write => !self.writing.is_empty(),
        }
    }

    /// 終わったスレッドの済んでいない仕事を捨てる (置いたバイトは残る)。
    ///
    /// # 契約
    /// - 後: `thread` の仕事はどちらの列にも無い @test(an_ended_thread_leaves_its_work)
    /// - 変える: self.reading, self.writing
    pub fn forget(&mut self, thread: ThreadId) {
        self.reading.retain(|(other, _)| *other != thread);
        self.writing.retain(|(other, _)| *other != thread);
    }
}

#[cfg(test)]
mod tests;
