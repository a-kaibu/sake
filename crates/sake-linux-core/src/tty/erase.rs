//! 行単位の入力で打った字を消す。

use super::termios::{Local, Termios};
use super::output::{continuation, control};
use super::Discipline;

/// 行単位の入力で消す範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Erasure {
    Character,
    Word,
    Line,
}

impl Discipline {
    /// `ECHOPRT` で消した字の並びを閉じる。
    pub(super) fn finish_erasing(&mut self, termios: &Termios) {
        if std::mem::replace(&mut self.erasing, false) {
            self.emit(termios, b'/');
        }
    }

    /// 組み立てている行から `how` の範囲を消す。`byte` は押された字。
    pub(super) fn erase(&mut self, termios: &Termios, byte: u8, how: Erasure) {
        if self.line.is_empty() {
            return;
        }
        let echo = termios.local(Local::ECHO);
        if how == Erasure::Line {
            if !echo {
                self.line.clear();
                return;
            }
            if !termios.local(Local::ECHO_KILL) || !termios.local(Local::ECHO_KILL_ERASE) || !termios.local(Local::ECHO_ERASE) {
                self.line.clear();
                self.finish_erasing(termios);
                self.echo(termios, byte);
                if termios.local(Local::ECHO_KILL) {
                    self.emit(termios, b'\n');
                }
                return;
            }
        }
        let mut in_word = false;
        while let Some(start) = self.line.iter().rposition(|&held| !continuation(termios, held)) {
            let Some(&lead) = self.line.get(start) else { break };
            if how == Erasure::Word {
                if lead.is_ascii_alphanumeric() || lead == b'_' {
                    in_word = true;
                } else if in_word {
                    break;
                }
            }
            let removed: Vec<u8> = self.line.drain(start..).collect();
            if echo {
                self.show_erased(termios, byte, how, &removed);
            }
            if how == Erasure::Character {
                break;
            }
        }
        if self.line.is_empty() && echo {
            self.finish_erasing(termios);
        }
    }

    /// 消した字 `removed` の後始末を元側に出す。
    fn show_erased(&mut self, termios: &Termios, byte: u8, how: Erasure, removed: &[u8]) {
        let Some(&lead) = removed.first() else { return };
        if termios.local(Local::ECHO_PRINT) {
            if !self.erasing {
                self.emit(termios, b'\\');
                self.erasing = true;
            }
            self.echo(termios, lead);
            for &rest in removed.iter().skip(1) {
                self.emit(termios, rest);
            }
        } else if how == Erasure::Character && !termios.local(Local::ECHO_ERASE) {
            self.echo(termios, byte);
        } else if lead == b'\t' {
            for _ in 0..self.tab_width(termios) {
                self.emit(termios, 8);
            }
        } else {
            let twice = control(lead) && termios.local(Local::ECHO_CONTROL);
            let columns = if twice { 2 } else { usize::from(!control(lead)) };
            for _ in 0..columns {
                for shown in [8, b' ', 8] {
                    self.emit(termios, shown);
                }
            }
        }
    }

    /// 消したタブが占めていた桁の数。残りの行を、前のタブか行の始まりまで数える。
    fn tab_width(&self, termios: &Termios) -> usize {
        let mut columns = 0_usize;
        let mut after_tab = false;
        for &held in self.line.iter().rev() {
            if held == b'\t' {
                after_tab = true;
                break;
            }
            if control(held) {
                if termios.local(Local::ECHO_CONTROL) {
                    columns = columns.saturating_add(2);
                }
            } else if !continuation(termios, held) {
                columns = columns.saturating_add(1);
            }
        }
        if !after_tab {
            columns = columns.saturating_add(self.line_column);
        }
        8_usize.saturating_sub(columns % 8)
    }
}
