//! `NSLog` の書く一行。形は kikizake の組 objc の appkit-mainmenu (macOS 26)。

use crate::calendar::Tm;

/// 一行に書くもの。
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    /// 今の時刻の欄。
    pub time: Tm,
    /// 秒の下の千分の一秒。
    pub millis: u32,
    /// プロセスの名前。
    pub program: &'a [u8],
    /// プロセスの番号。
    pub process: u32,
    /// スレッドの番号。
    pub thread: u64,
    /// 書式を読んだ後の文字 (UTF-8)。
    pub message: &'a [u8],
}

impl Line<'_> {
    /// `年-月-日 時:分:秒.千分の一秒 名前[プロセス:スレッド] 文字` と改行。文字が改行で終われば足さない。
    #[must_use]
    pub fn written(&self) -> Vec<u8> {
        let Line { time, millis, program, process, thread, message } = *self;
        let (year, month) = (time.year.saturating_add(1900), time.month.saturating_add(1));
        let mut line = format!("{year:04}-{month:02}-{:02} {:02}:{:02}:{:02}.{millis:03} ", time.day, time.hour, time.minute, time.second).into_bytes();
        line.extend_from_slice(program);
        line.extend_from_slice(format!("[{process}:{thread}] ").as_bytes());
        line.extend_from_slice(message);
        if message.last() != Some(&b'\n') {
            line.push(b'\n');
        }
        line
    }
}

#[cfg(test)]
mod tests;
