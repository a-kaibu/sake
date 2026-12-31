//! 従属側の書いたものと、こだまの加工 (`OPOST`)。

use super::termios::{self, Termios};
use super::Discipline;

/// 元側が読むまで置ける出力の上限 (実機で 1 バイトずつ書いて、待つようになるまでの長さ)。
pub(super) const OUTPUT_LIMIT: usize = 20_480;

/// 制御の字 (`iscntrl`)。
pub(super) const fn control(byte: u8) -> bool {
    byte < 32 || byte == 127
}

/// UTF-8 の後ろの字 (`IUTF8` のときは桁を進めない)。
pub(super) const fn continuation(termios: &Termios, byte: u8) -> bool {
    termios.input_has(termios::IUTF8) && byte & 0xC0 == 0x80
}

impl Discipline {
    /// 従属側が `bytes` を書く。受け取った数を返す。出力を止めているか置き場が一杯なら 0。
    ///
    /// # 契約
    /// - 後: 受け取った分は加工して元側が読める @test(sake-tty-core tests::written_output_is_processed)
    #[flux_rs::spec(fn(&mut Self, &Termios, &[u8][@length]) -> usize{taken: taken <= length})]
    pub fn write(&mut self, termios: &Termios, bytes: &[u8]) -> usize {
        if self.stopped {
            return 0;
        }
        self.release();
        let mut taken = 0_usize;
        for &byte in bytes {
            if self.output.len() >= OUTPUT_LIMIT {
                break;
            }
            self.emit(termios, byte);
            taken = taken.saturating_add(1);
        }
        taken
    }

    /// 一字を出力へ加工して置く。
    pub(super) fn emit(&mut self, termios: &Termios, byte: u8) {
        if !termios.output_has(termios::OPOST) {
            self.put(byte);
            return;
        }
        let mut byte = byte;
        match byte {
            b'\n' => {
                if termios.output_has(termios::ONLRET) {
                    self.column = 0;
                }
                if termios.output_has(termios::ONLCR) {
                    (self.column, self.line_column) = (0, 0);
                    self.put(b'\r');
                } else {
                    self.line_column = self.column;
                }
            }
            b'\r' => {
                if termios.output_has(termios::ONOCR) && self.column == 0 {
                    return;
                }
                if termios.output_has(termios::OCRNL) {
                    byte = b'\n';
                    if termios.output_has(termios::ONLRET) {
                        (self.column, self.line_column) = (0, 0);
                    }
                } else {
                    (self.column, self.line_column) = (0, 0);
                }
            }
            b'\t' => {
                let spaces = 8_usize.saturating_sub(self.column % 8);
                self.column = self.column.saturating_add(spaces);
                if termios.expands_tabs() {
                    for _ in 0..spaces {
                        self.put(b' ');
                    }
                    return;
                }
            }
            8 => self.column = self.column.saturating_sub(1),
            _ => {
                if !control(byte) {
                    if termios.output_has(termios::OLCUC) {
                        byte = byte.to_ascii_uppercase();
                    }
                    if !continuation(termios, byte) {
                        self.column = self.column.saturating_add(1);
                    }
                }
            }
        }
        self.put(byte);
    }

    /// 加工した一字を置く。止めている間のもの (こだま) は、再開するまで分けて置く。
    fn put(&mut self, byte: u8) {
        if self.stopped {
            self.held.push_back(byte);
        } else {
            self.output.push_back(byte);
        }
    }
}
