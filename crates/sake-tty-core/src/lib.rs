//! Linux の疑似端末: 行の扱い (line discipline) と、元側と従属側の間の状態。入出力も OS の番号も持たない。
//!
//! 端末の元側 (master) に書いたものは入力として扱い ([`Discipline::receive`])、従属側 (slave) に書いたものは出力の加工を
//! 通して元側へ渡る ([`Discipline::write`])。出力の欄の位置は、消すときの桁の数え方に使う。

use std::collections::VecDeque;

// Flux の標準ライブラリの篩型。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

mod erase;
mod input;
mod output;
mod pseudo;
mod termios;

pub use self::input::Signaled;
pub use self::pseudo::{Access, Caller, Controlling, End, Flow, Opener, Pseudo, Refused, Queue, Readiness, Stall, Urgency, Verdict, Wait};
pub use self::termios::{Control, Local, Termios, TERMIOS_SIZE};

/// 行を一つ組み立てる置き場の上限。改行のために一つ空ける (`N_TTY_BUF_SIZE`)。
const LINE_LIMIT: usize = 4095;

/// 読める形になった一まとまり。`eof` の空のものは、読むと 0 バイトになる。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Chunk {
    bytes: Vec<u8>,
}

/// 一つの端末の行の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discipline {
    /// 組み立てている行 (行単位の入力のとき)。
    line: Vec<u8>,
    /// 読める形になったもの。
    ready: VecDeque<Chunk>,
    /// 次の一字をそのまま入れる (`VLNEXT` の後)。
    literal: bool,
    /// 出力を止めている (`VSTOP` の後)。
    stopped: bool,
    /// 出力の今の桁。
    column: usize,
    /// 今の行の始まりの桁。
    line_column: usize,
    /// `ECHOPRT` の消した字を並べている間。
    erasing: bool,
    /// 元側が読める出力。
    output: VecDeque<u8>,
    /// 出力を止めている間に起きたこだま。
    held: VecDeque<u8>,
}

impl Discipline {
    /// 従属側が `room` バイトまで読めるもの。無ければ `None`。
    ///
    /// # 契約
    /// - 後: 行単位の入力なら一行まで、他はあるだけ @test(sake-tty-core tests::lines_are_read_one_at_a_time)
    pub fn read(&mut self, termios: &Termios, room: usize) -> Option<Vec<u8>> {
        if !termios.local(Local::CANONICAL) {
            let mut taken = Vec::new();
            while taken.len() < room && let Some(chunk) = self.ready.front_mut() {
                let count = chunk.bytes.len().min(room.saturating_sub(taken.len()));
                taken.extend(chunk.bytes.drain(..count));
                if chunk.bytes.is_empty() {
                    self.ready.pop_front();
                }
            }
            return if taken.is_empty() { None } else { Some(taken) };
        }
        let chunk = self.ready.front_mut()?;
        let count = chunk.bytes.len().min(room);
        let taken: Vec<u8> = chunk.bytes.drain(..count).collect();
        if chunk.bytes.is_empty() {
            self.ready.pop_front();
        }
        Some(taken)
    }

    /// 元側が `room` バイトまで読める出力。無ければ `None`。
    ///
    /// # 契約
    /// - 後: 古いものから。止めている間のこだまは、再開するまで出ない @test(sake-tty-core tests::stopped_output_waits)
    pub fn take_output(&mut self, room: usize) -> Option<Vec<u8>> {
        if self.output.is_empty() || room == 0 {
            return None;
        }
        let count = self.output.len().min(room);
        Some(self.output.drain(..count).collect())
    }

    /// 従属側の書き込みを止めているか。
    #[must_use]
    pub const fn stopped(&self) -> bool {
        self.stopped
    }

    /// 端末の設定が `before` から `after` に替わった。
    ///
    /// # 契約
    /// - 後: 行単位をやめると、組み立てている行は読める @test(sake-tty-core tests::leaving_line_mode_releases_the_line)
    pub fn reconfigure(&mut self, before: &Termios, after: &Termios) {
        if before.local(Local::CANONICAL) && !after.local(Local::CANONICAL) && !self.line.is_empty() {
            let bytes = std::mem::take(&mut self.line);
            self.ready.push_back(Chunk { bytes });
        }
        if !after.input_has(termios::IXON) {
            self.stopped = false;
        }
    }

    /// 止めていなければ、止めていた間のこだまを出力へ並べる。
    fn release(&mut self) {
        if !self.stopped {
            self.output.append(&mut self.held);
        }
    }

    /// 出力を再開する。
    fn resume(&mut self) {
        self.stopped = false;
        self.release();
    }

    /// 従属側がまだ読んでいない、読める形の長さ。
    fn readable(&self) -> usize {
        self.ready.iter().map(|chunk| chunk.bytes.len()).fold(0, usize::saturating_add)
    }

    /// 打たれて、従属側が読んでいないもの全ての長さ。
    fn pending(&self) -> usize {
        self.readable().saturating_add(self.line.len())
    }

    /// 従属側がまだ読んでいない入力を捨てる。
    fn discard_input(&mut self) {
        self.line.clear();
        self.ready.clear();
        self.erasing = false;
    }

    /// 元側がまだ読んでいない出力を捨てる。
    fn discard_output(&mut self) {
        self.output.clear();
        self.held.clear();
    }
}

#[cfg(test)]
mod tests;
