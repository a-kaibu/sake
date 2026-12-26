//! ゲームの流れの PNG の画素の塊を、Windows の読み手と同じ順と大きさで読み足す。
//!
//! どこまで読み足すかは呼ぶ側が決める (展開できた行が足りなければ [`Fetching::more`])。規則は Windows 実機で測った
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの PNG」)。

use std::num::TryFromIntError;

use sake_save::Save;

use super::{Answer, Ask};

#[cfg(test)]
mod tests;

/// 読み手が一度に読む大きさ。
const PORTION: u32 = 5120;

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 前の塊の位置へ移った。
    #[save(1)]
    AtPrevious,
    /// 前の塊の見出しを読んだ。
    #[save(2)]
    Previous,
    /// 今の塊の見出しを読むために移った。
    #[save(3)]
    AtHeader,
    /// 今の塊の見出しを読んだ。
    #[save(4)]
    Header,
    /// 切れ端を読むために移った。
    #[save(5)]
    AtPiece,
    /// 切れ端を読んだ。
    #[save(6)]
    Piece(#[save(1)] u32),
    /// 次に読み足せる。
    #[save(7)]
    Waiting,
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetched {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 切れ端を読み足した。
    Grown,
    /// 切れ端が頼んだより短く、届いた分だけを読み足した。行が揃えば Windows も写しを終える。足りないときは測っていない。
    Cut,
    /// 次の塊が画素の塊でない。
    Ended,
    /// 呼び出しが失敗した。`first` は、まだ画素を一つも読み足していないうちの失敗。
    Failed {
        /// 返った HRESULT。
        result: u32,
        /// 画素を読み足す前か。
        first: bool,
    },
    /// 塊の見出しの短い読み。Windows の答えは測っていない。
    Unmeasured,
}

/// 画素の塊を読み足す途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Fetching {
    /// 直前の呼び出し。
    #[save(1)]
    stage: Stage,
    /// 今の塊の番目。
    #[save(2)]
    index: u32,
    /// 前の塊の位置。
    #[save(3)]
    previous: u64,
    /// 今の塊の位置。
    #[save(4)]
    at: u64,
    /// 今の塊の中身の長さ。
    #[save(5)]
    len: u32,
    /// 今の塊の見出しと中身のうち、読んだバイト数。
    #[save(6)]
    done: u32,
    /// 読んだ画素の流れ。
    #[save(7)]
    pixels: Vec<u8>,
    /// 読み足した流れの切れ目。
    #[save(8)]
    seams: Vec<u64>,
    /// 流れの大きさ。塊の中身の長さは、ここに入る分まで。
    #[save(9, absent = u64::MAX)]
    size: u64,
}

/// 最初の画素の塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct First {
    /// 塊の位置。
    pub at: u64,
    /// 中身の長さ。
    pub len: u32,
}

impl Fetching {
    /// 大きさ `size` の流れの、最初の画素の塊 `first` から読み始める。
    ///
    /// # 契約
    /// - 後: 最初の呼び出しは塊の位置への移動 @test(sake_windowscodecs_core::incoming::pixels::tests::one_chunk_is_read_in_portions)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub const fn new(first: First, size: u64) -> (Self, Ask) {
        let First { at, len } = first;
        (Self { stage: Stage::AtHeader, index: 0, previous: at, at, len, done: 0, pixels: Vec::new(), seams: Vec::new(), size }, Ask::Go { at })
    }

    /// 読み足した画素の流れ。
    ///
    /// # 契約
    /// - 後: 読んだ順の中身 @test(sake_windowscodecs_core::incoming::pixels::tests::one_chunk_is_read_in_portions)
    ///
    /// 篩型で絞らない: 状態はどれでも
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// 読み足した流れの切れ目 (それまでのバイト数)。
    ///
    /// # 契約
    /// - 後: 切れ端ごとに一つ @test(sake_windowscodecs_core::incoming::pixels::tests::one_chunk_is_read_in_portions)
    ///
    /// 篩型で絞らない: 状態はどれでも
    #[must_use]
    pub fn seams(&self) -> &[u64] {
        &self.seams
    }

    /// [`Fetched::Grown`] の後、次の切れ端を読み始める。
    ///
    /// # 契約
    /// - 後: 同じ塊に残りがあれば移動して読み、無ければ今の塊の見出しを読み直してから次の塊へ @test(sake_windowscodecs_core::incoming::pixels::tests::later_chunks_reread_the_previous_header)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    pub fn more(&mut self) -> Ask {
        if self.done < self.len.saturating_add(8) {
            self.stage = Stage::AtPiece;
            return Ask::Go { at: self.at.saturating_add(u64::from(self.done)) };
        }
        self.previous = self.at;
        self.at = self.at.saturating_add(u64::from(self.len)).saturating_add(12);
        self.index = self.index.saturating_add(1);
        self.done = 0;
        self.stage = Stage::AtPrevious;
        Ask::Go { at: self.previous }
    }

    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 頼んだより短い読みは `Unmeasured` @test(sake_windowscodecs_core::incoming::pixels::tests::failures_tell_whether_pixels_came)
    /// - 後: 次の呼び出し、読み足し、終わり、失敗のどれか @test(sake_windowscodecs_core::incoming::pixels::tests::failures_tell_whether_pixels_came)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
    pub fn step(&mut self, answer: &Answer) -> Fetched {
        if answer.result & 0x8000_0000 != 0 {
            return Fetched::Failed { result: answer.result, first: self.seams.is_empty() };
        }
        match self.stage {
            Stage::AtPrevious => self.ask(Stage::Previous, Ask::Read { len: 8 }),
            Stage::Previous if answer.bytes.len() < 8 => Fetched::Unmeasured,
            Stage::Previous => self.ask(Stage::AtHeader, Ask::Go { at: self.at }),
            Stage::AtHeader => self.ask(Stage::Header, Ask::Read { len: 8 }),
            Stage::Header => self.headed(&answer.bytes),
            Stage::AtPiece => {
                let len = self.piece();
                self.ask(Stage::Piece(len), Ask::Read { len })
            }
            Stage::Piece(len) => self.grown(len, &answer.bytes),
            Stage::Waiting => Fetched::Unmeasured,
        }
    }

    /// 次の呼び出しを出して、`stage` で待つ。
    ///
    /// # 契約
    /// - 後: 呼び出し @test(sake_windowscodecs_core::incoming::pixels::tests::one_chunk_is_read_in_portions)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの呼び出しでも
    const fn ask(&mut self, stage: Stage, ask: Ask) -> Fetched {
        self.stage = stage;
        Fetched::Ask(ask)
    }

    /// 今の塊の見出しを読んだ後。
    ///
    /// # 契約
    /// - 拒む: 見出しの短い読みは `Unmeasured` @test(sake_windowscodecs_core::incoming::pixels::tests::failures_tell_whether_pixels_came)
    /// - 後: 中身の長さは流れの大きさに入る分まで @test(sake_windowscodecs_core::incoming::pixels::tests::a_cut_chunk_is_clamped_to_the_stream)
    /// - 後: 画素の塊なら最初の切れ端へ移り、ほかの塊なら終わり @test(sake_windowscodecs_core::incoming::pixels::tests::later_chunks_reread_the_previous_header)
    /// - 変える: self
    ///
    /// 篩型で絞らない: バイト列はどれでも (拒む)
    fn headed(&mut self, bytes: &[u8]) -> Fetched {
        let Some(&[a, b, c, d, e, f, g, h]) = bytes.first_chunk::<8>() else { return Fetched::Unmeasured };
        if [e, f, g, h] != *b"IDAT" {
            return Fetched::Ended;
        }
        let declared = u32::from_be_bytes([a, b, c, d]);
        let body = self.size.saturating_sub(self.at.saturating_add(8));
        self.len = match u32::try_from(body) {
            Ok(held) => declared.min(held),
            // u32 に収まらないほど残っていれば、塊の長さがそのまま入る。
            Err(TryFromIntError { .. }) => declared,
        };
        self.ask(Stage::AtPiece, Ask::Go { at: self.at })
    }

    /// 次の切れ端の大きさ。塊の最初の切れ端は、後ろの検査の数 (最初の塊は次の塊の見出しも) まで読む。
    ///
    /// # 契約
    /// - 後: [`PORTION`] 以下 @test(sake_windowscodecs_core::incoming::pixels::tests::one_chunk_is_read_in_portions)
    ///
    /// 篩型で絞らない: 状態はどれでも
    fn piece(&self) -> u32 {
        let extra = if self.index == 0 { 20 } else { 12 };
        let left = if self.done == 0 { self.len.saturating_add(extra) } else { self.len.saturating_add(8).saturating_sub(self.done) };
        left.min(PORTION)
    }

    /// 頼んだ `len` バイトの切れ端を読んだ後。
    ///
    /// # 契約
    /// - 後: 中身のバイトだけを画素の流れに足し、短ければ `Cut` @test(sake_windowscodecs_core::incoming::pixels::tests::failures_tell_whether_pixels_came)
    /// - 後: 中身のバイトだけを画素の流れに足す @test(sake_windowscodecs_core::incoming::pixels::tests::one_chunk_is_read_in_portions)
    /// - 変える: self
    ///
    /// 篩型で絞らない: バイト列はどれでも (拒む)
    fn grown(&mut self, len: u32, bytes: &[u8]) -> Fetched {
        let Ok(read) = u32::try_from(bytes.len()) else { return Fetched::Unmeasured };
        // 塊の見出しの 8 バイトの後から、中身の終わりまで。
        let skip = 8_u32.saturating_sub(self.done);
        let end = self.len.saturating_add(8).saturating_sub(self.done).min(read);
        let (Ok(skip), Ok(end)) = (usize::try_from(skip), usize::try_from(end)) else { return Fetched::Unmeasured };
        if let Some(body) = bytes.get(skip..end) {
            self.pixels.extend_from_slice(body);
        }
        self.done = self.done.saturating_add(read).min(self.len.saturating_add(8));
        let Ok(total) = u64::try_from(self.pixels.len()) else { return Fetched::Unmeasured };
        self.seams.push(total);
        self.stage = Stage::Waiting;
        if read < len { Fetched::Cut } else { Fetched::Grown }
    }
}
