//! 返事を受け取りながら読む。受け取ったバイトをどこで区切って渡しても同じ答えになる。
//!
//! 本文の区切り方は Windows 実機で測った (docs/measured/wininet.md)。
//! - HEAD への返事と 204 と 304 は本文が無い。
//! - `Transfer-Encoding: chunked` は `Content-Length` より優先し、大きさの行の `;` の後ろと終わりの後ろの行は使わない。
//! - `Content-Length` より先に閉じれば、届いた分が本文。長さより後ろのバイトは捨てる。
//! - どちらも無ければ、閉じるまでが本文。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::head::{self, Broken, Head, Read, next_line};

/// 本文の残りの区切り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 見出しを待つ。
    Head,
    /// 残りの長さ。
    Length(u32),
    /// 閉じるまで。
    Close,
    /// チャンクの大きさの行を待つ。
    ChunkSize,
    /// チャンクの残りの長さ。
    Chunk(u32),
    /// チャンクの後ろの行の終わりを待つ。
    ChunkEnd,
    /// 長さ 0 のチャンクの後の行を待つ。
    Trailer,
    /// 本文を全て受け取った。
    Done,
}

/// 返事の受け取り。
#[derive(Clone, Debug, Save)]
pub struct Response {
    /// まだ読んでいない受け取ったバイト。
    pending: Vec<u8>,
    stage: Stage,
    head: Option<Head>,
    /// 読み出していない本文。
    body: Vec<u8>,
    /// 要求が HEAD。
    headless: bool,
    /// 本文の終わりが、閉じる前に分かる区切り方。
    framed: bool,
    /// 返事の終わりの後ろにもバイトが届いた。
    surplus: bool,
    /// 決まった終わりの前に閉じた。
    truncated: bool,
}

impl Response {
    /// `headless` は要求が HEAD。
    #[must_use]
    pub const fn new(headless: bool) -> Self {
        Self { pending: Vec::new(), stage: Stage::Head, head: None, body: Vec::new(), headless, framed: false, surplus: false, truncated: false }
    }

    /// 通信せずに、覚えた見出しと本文を返す返事。見出しが無ければ何も返さない。
    #[must_use]
    pub fn replayed(answer: Option<(Head, Vec<u8>)>) -> Self {
        let mut response = Self { stage: Stage::Done, framed: true, ..Self::new(false) };
        if let Some((head, body)) = answer {
            response.head = Some(head);
            response.body = body;
        }
        response
    }

    /// 本文を欠けずに受け取り、全て読み出した。
    #[must_use]
    pub const fn drained(&self) -> bool {
        self.finished() && !self.truncated && self.body.is_empty()
    }

    /// 見出し。
    #[must_use]
    pub const fn head(&self) -> Option<&Head> {
        self.head.as_ref()
    }

    /// 本文を全て受け取った。
    #[must_use]
    pub const fn finished(&self) -> bool {
        matches!(self.stage, Stage::Done)
    }

    /// 本文の終わりが、相手が閉じる前に分かる。
    #[must_use]
    pub const fn framed(&self) -> bool {
        self.framed
    }

    /// 返事の終わりの後ろにもバイトが届いた。
    #[must_use]
    pub const fn surplus(&self) -> bool {
        self.surplus
    }

    /// 本文がチャンクに分かれている。
    #[must_use]
    pub fn chunked(&self) -> bool {
        self.head.as_ref().is_some_and(|head| head.value(b"transfer-encoding").is_some())
    }

    /// 読み出していない本文の長さ。
    #[must_use]
    pub const fn available(&self) -> usize {
        self.body.len()
    }

    /// 本文を `room` バイトまで読み出す。
    pub fn take(&mut self, room: usize) -> Vec<u8> {
        let size = room.min(self.body.len());
        self.body.drain(..size).collect()
    }

    /// 受け取ったバイトを足す。
    ///
    /// # Errors
    ///
    /// 読めない返事。
    ///
    /// # 契約
    /// - 後: 区切り方によらず同じ見出しと本文 @test(split_feeding_reads_the_same)
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), Broken> {
        self.pending.extend_from_slice(bytes);
        self.advance(false)
    }

    /// 相手が閉じた。
    ///
    /// # Errors
    ///
    /// 読めない返事。
    pub fn close(&mut self) -> Result<(), Broken> {
        self.advance(true)?;
        self.truncated |= !matches!(self.stage, Stage::Close | Stage::Done);
        self.stage = Stage::Done;
        Ok(())
    }

    fn advance(&mut self, closed: bool) -> Result<(), Broken> {
        loop {
            if !self.step(closed)? {
                return Ok(());
            }
        }
    }

    /// `pending` の先頭から `size` バイトを捨てる。
    fn drop_front(&mut self, size: usize) {
        let size = size.min(self.pending.len());
        self.pending.drain(..size);
    }

    /// `remaining` バイトまで本文に移し、残りの長さを返す。
    fn feed(&mut self, remaining: u32) -> u32 {
        let size = sake_num::host_len(remaining).min(self.pending.len());
        self.body.extend(self.pending.drain(..size));
        remaining.saturating_sub(sake_num::len32(size).absent(Absent::OutOfRange, remaining))
    }

    /// 一歩進む。進めなければ偽。
    fn step(&mut self, closed: bool) -> Result<bool, Broken> {
        match self.stage {
            Stage::Head => self.read_head(closed),
            Stage::Length(remaining) => {
                let left = self.feed(remaining);
                self.stage = if left == 0 { Stage::Done } else { Stage::Length(left) };
                Ok(left == 0)
            }
            Stage::Close => {
                self.body.append(&mut self.pending);
                Ok(false)
            }
            Stage::ChunkSize => self.read_size(),
            Stage::Chunk(remaining) => {
                let left = self.feed(remaining);
                self.stage = if left == 0 { Stage::ChunkEnd } else { Stage::Chunk(left) };
                Ok(left == 0)
            }
            Stage::ChunkEnd => {
                let Some((line, used)) = next_line(&self.pending) else { return Ok(false) };
                if !line.is_empty() {
                    return Err(Broken::Chunk);
                }
                self.drop_front(used);
                self.stage = Stage::ChunkSize;
                Ok(true)
            }
            Stage::Trailer => {
                let Some((line, used)) = next_line(&self.pending) else { return Ok(false) };
                if line.is_empty() {
                    self.stage = Stage::Done;
                }
                self.drop_front(used);
                Ok(true)
            }
            Stage::Done => {
                self.surplus |= !self.pending.is_empty();
                self.pending.clear();
                Ok(false)
            }
        }
    }

    fn read_head(&mut self, closed: bool) -> Result<bool, Broken> {
        match head::read(&self.pending, closed)? {
            Read::More => Ok(false),
            Read::Simple => {
                self.head = Some(Head::simple());
                self.framed = false;
                self.stage = Stage::Close;
                Ok(true)
            }
            Read::Head(head, used) => {
                self.drop_front(used);
                self.stage = self.framing(&head)?;
                self.framed = !matches!(self.stage, Stage::Close);
                self.head = Some(head);
                Ok(true)
            }
        }
    }

    /// 見出し `head` の後の本文の区切り方。
    fn framing(&self, head: &Head) -> Result<Stage, Broken> {
        if self.headless || matches!(head.status, 204 | 304) {
            return Ok(Stage::Done);
        }
        if let Some(coding) = head.value(b"transfer-encoding") {
            return if coding.eq_ignore_ascii_case(b"chunked") { Ok(Stage::ChunkSize) } else { Err(Broken::Unmeasured) };
        }
        let Some(length) = head.value(b"content-length") else { return Ok(Stage::Close) };
        let length = core::str::from_utf8(length).ok().and_then(|text| text.parse().ok()).ok_or(Broken::Unmeasured)?;
        Ok(if length == 0 { Stage::Done } else { Stage::Length(length) })
    }

    fn read_size(&mut self) -> Result<bool, Broken> {
        let Some((line, used)) = next_line(&self.pending) else { return Ok(false) };
        let end = line.iter().position(|&byte| byte == b';').absent(Absent::NotFound, line.len());
        let digits = line.get(..end).absent_default(Absent::PastEnd);
        if digits.is_empty() || !digits.iter().all(u8::is_ascii_hexdigit) {
            return Err(Broken::Chunk);
        }
        let size = core::str::from_utf8(digits).ok().and_then(|text| u32::from_str_radix(text, 16).ok()).ok_or(Broken::Chunk)?;
        self.drop_front(used);
        self.stage = if size == 0 { Stage::Trailer } else { Stage::Chunk(size) };
        Ok(true)
    }
}
