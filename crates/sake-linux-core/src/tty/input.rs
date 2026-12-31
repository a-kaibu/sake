//! 元側の書いたもの (入力) の扱い。

use super::termios::{self, Control, Local, Termios};
use super::erase::Erasure;
use super::output::control;
use super::{Chunk, Discipline, LINE_LIMIT};

/// 入力の特別な字が起こすシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signaled {
    /// `SIGINT`。
    Interrupt,
    /// `SIGQUIT`。
    Quit,
    /// `SIGTSTP`。
    Suspend,
}

/// 改行の字のこだま。そのままか、`VLNEXT` の後で `^J` の形か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Newline {
    Real,
    Shown,
}

impl Discipline {
    /// 元側が一字 `byte` を書いた。従属側の前面のプロセスグループに送るシグナルがあれば返す。
    ///
    /// # 契約
    /// - 後: Linux の端末の行の扱いと同じ @test(sake-linux-core tty::tests::input_is_handled_like_linux)
    pub fn receive(&mut self, termios: &Termios, byte: u8) -> Option<Signaled> {
        let mut byte = byte;
        if termios.input_has(termios::ISTRIP) {
            byte &= 0x7F;
        }
        if termios.input_has(termios::IUCLC) && termios.local(Local::EXTENDED) {
            byte = byte.to_ascii_lowercase();
        }
        if std::mem::replace(&mut self.literal, false) {
            self.accept(termios, byte, Newline::Shown);
            return None;
        }
        let is = |which| byte != 0 && byte == termios.character(which);
        if termios.input_has(termios::IXON) {
            if is(Control::Start) {
                self.stopped = false;
                return None;
            }
            if is(Control::Stop) {
                self.stopped = true;
                return None;
            }
            if termios.input_has(termios::IXANY) {
                self.stopped = false;
            }
        }
        if termios.local(Local::SIGNALS) {
            let signaled = if is(Control::Interrupt) {
                Some(Signaled::Interrupt)
            } else if is(Control::Quit) {
                Some(Signaled::Quit)
            } else if is(Control::Suspend) {
                Some(Signaled::Suspend)
            } else {
                None
            };
            if signaled.is_some() {
                self.interrupt(termios, byte);
                return signaled;
            }
        }
        if byte == b'\r' {
            if termios.input_has(termios::IGNCR) {
                return None;
            }
            if termios.input_has(termios::ICRNL) {
                byte = b'\n';
            }
        } else if byte == b'\n' && termios.input_has(termios::INLCR) {
            byte = b'\r';
        }
        if termios.local(Local::CANONICAL) && self.edit(termios, byte) {
            return None;
        }
        self.accept(termios, byte, Newline::Real);
        None
    }

    /// シグナルの字。`NOFLSH` でなければ、読んでいない入力と出力を捨てる。
    fn interrupt(&mut self, termios: &Termios, byte: u8) {
        if !termios.local(Local::NO_FLUSH) {
            self.line.clear();
            self.ready.clear();
            self.output.clear();
            self.erasing = false;
        }
        self.stopped = false;
        if termios.local(Local::ECHO) {
            self.finish_erasing(termios);
            self.echo(termios, byte);
        }
    }

    /// 行単位の入力の特別な字なら扱って `true`。
    fn edit(&mut self, termios: &Termios, byte: u8) -> bool {
        let is = |which| byte != 0 && byte == termios.character(which);
        let extended = termios.local(Local::EXTENDED);
        if is(Control::Erase) {
            self.erase(termios, byte, Erasure::Character);
        } else if is(Control::Kill) {
            self.erase(termios, byte, Erasure::Line);
        } else if extended && is(Control::WordErase) {
            self.erase(termios, byte, Erasure::Word);
        } else if extended && is(Control::Literal) {
            self.literal = true;
            if termios.local(Local::ECHO) && termios.local(Local::ECHO_CONTROL) {
                self.finish_erasing(termios);
                self.emit(termios, b'^');
                self.emit(termios, 8);
            }
        } else if extended && is(Control::Reprint) && termios.local(Local::ECHO) {
            self.finish_erasing(termios);
            self.echo(termios, byte);
            self.emit(termios, b'\n');
            for shown in self.line.clone() {
                self.echo(termios, shown);
            }
        } else if byte == b'\n' {
            if termios.local(Local::ECHO) || termios.local(Local::ECHO_NEWLINE) {
                self.emit(termios, b'\n');
            }
            self.line.push(byte);
            self.finish_line();
        } else if is(Control::End) {
            self.finish_line();
        } else if is(Control::Line) || extended && is(Control::SecondLine) {
            if termios.local(Local::ECHO) {
                self.echo_at_line_start(termios, byte);
            }
            self.line.push(byte);
            self.finish_line();
        } else {
            return false;
        }
        true
    }

    fn finish_line(&mut self) {
        let bytes = std::mem::take(&mut self.line);
        self.ready.push_back(Chunk { bytes });
    }

    /// 普通の字: こだまを返して置く。
    fn accept(&mut self, termios: &Termios, byte: u8, newline: Newline) {
        if termios.local(Local::ECHO) {
            self.finish_erasing(termios);
            if byte == b'\n' && newline == Newline::Real {
                self.emit(termios, byte);
            } else {
                self.echo_at_line_start(termios, byte);
            }
        }
        let twice = byte == 0xFF && termios.input_has(termios::PARMRK) && !termios.input_has(termios::ISTRIP);
        for _ in 0..if twice { 2 } else { 1 } {
            if termios.local(Local::CANONICAL) {
                if self.line.len() < LINE_LIMIT {
                    self.line.push(byte);
                }
            } else {
                match self.ready.back_mut() {
                    Some(chunk) if chunk.bytes.len() < LINE_LIMIT => chunk.bytes.push(byte),
                    _ => self.ready.push_back(Chunk { bytes: vec![byte] }),
                }
            }
        }
    }

    fn echo_at_line_start(&mut self, termios: &Termios, byte: u8) {
        if self.line.is_empty() {
            self.line_column = self.column;
        }
        self.echo(termios, byte);
    }

    /// こだま。`ECHOCTL` なら制御の字は `^X` の形。
    pub(super) fn echo(&mut self, termios: &Termios, byte: u8) {
        if termios.local(Local::ECHO_CONTROL) && control(byte) && byte != b'\t' {
            self.emit(termios, b'^');
            self.emit(termios, byte ^ 0o100);
        } else {
            self.emit(termios, byte);
        }
    }
}
