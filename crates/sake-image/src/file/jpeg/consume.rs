//! 段階の無い JPEG を上の行から順に解読するとき、ファイルのどこまで要るか。
//!
//! Windows の読み手はゲームの流れを 4096 バイトずつ読み、足りなくなった行で次を読む。要る所は libjpeg (32 ビットの置き場) の
//! ビットの読み方で決まる: 残りが要る数より少なければ、25 ビット以上になるまでバイトを足す。実機の 3600 通りで確かめた
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::Shrink;

#[cfg(test)]
mod tests;

/// 置き場のビットをこれ以上にする。
const ENOUGH: u32 = 25;
/// 表を一度に引くビットの数。
const LOOK: u32 = 8;

/// 解読の進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reached {
    /// 求める行まで解読できる。
    Ready,
    /// ファイルの続きが要る。
    More,
    /// 読む順を測っていない作り (段階のある絵、走査の分かれた絵、この細かさ、壊れた符号)。
    Unmeasured,
}

/// ビットの読み手。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Bits {
    /// 次に読むバイトの位置。
    #[save(1)]
    pub(super) at: u64,
    /// 読んだビット。下の `left` 個が残り。
    #[save(2)]
    pub(super) held: u64,
    /// 残りのビットの数。
    #[save(3)]
    pub(super) left: u32,
    /// 印に当たって、もうバイトを足さない。
    #[save(4)]
    pub(super) marked: bool,
}

/// 解読の途中。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Consumed {
    /// ビットの読み手。走査の始まりを決める前は使わない。
    #[save(1)]
    bits: Bits,
    /// 解読した MCU の数。
    #[save(2)]
    done: u32,
}

/// ハフマン符号の表。
#[derive(Clone, Debug, Default)]
pub(super) struct Table {
    /// 長さごとの符号の数 (長さ 1 から 16)。
    counts: [u8; 16],
    /// 符号の順の値。
    symbols: Vec<u8>,
}

impl Table {
    /// `length` ビットの符号 `code` の値。
    ///
    /// # 契約
    /// - 拒む: その長さに無い符号は `None` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 正準の順の値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    ///
    /// 篩型で絞らない: 符号はどの値でも (拒む)
    fn symbol(&self, length: u32, code: u32) -> Option<u8> {
        let mut first = 0_u32;
        let mut index = 0_u32;
        for (bits, &count) in (1..=length).zip(&self.counts) {
            let count = u32::from(count);
            if bits == length {
                let offset = code.checked_sub(first).filter(|&offset| offset < count)?;
                return self.symbols.get(usize::try_from(index.checked_add(offset)?).ok()?).copied();
            }
            index = index.saturating_add(count);
            first = first.saturating_add(count).saturating_mul(2);
        }
        None
    }
}

/// 走査を読むのに要る見出し。
#[derive(Debug, Default)]
pub(super) struct Head {
    /// 直流の表。
    pub(super) plain: [Table; 4],
    /// 交流の表。
    pub(super) runs: [Table; 4],
    /// 絵の高さ。
    pub(super) height: u32,
    /// MCU の横の数と縦の数。
    pub(super) across: u32,
    down: u32,
    /// MCU の中のブロックごとの、直流と交流の表の番号。
    blocks: Vec<(usize, usize)>,
    /// 縦が半分の色の部品があり、前後の行を見る。
    context: bool,
    /// 再開の印の間の MCU の数。
    pub(super) interval: u32,
    /// 走査の始まり。
    scan: u64,
}

impl Head {
    /// MCU の一辺の画素の数。
    ///
    /// # 契約
    /// - 後: 色の部品が半分の絵は 16、他は 8 @test(sake_image::file::jpeg::consume::tests::a_shrunk_decode_needs_no_rows_below)
    ///
    /// 篩型で絞らない: 見出しはどれでも
    const fn side(&self) -> u32 {
        if self.context { 16 } else { 8 }
    }
}

/// 見出しを読めなかった理由。
pub(super) enum Stop {
    More,
    Unmeasured,
    /// ビットが足りないまま、印か流れの終わりに当たった。
    Cut,
}

/// `data` の `at` から `len` バイト。
///
/// # 契約
/// - 拒む: 届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more)
/// - 後: その範囲 @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
pub(super) fn span(data: &[u8], at: usize, len: usize) -> Result<&[u8], Stop> {
    data.get(at..).and_then(|rest| rest.get(..len)).ok_or(Stop::More)
}

/// 走査の見出しまで読む。
///
/// # 契約
/// - 拒む: 届いていなければ `More`、測っていない作りは `Unmeasured` @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more) @test(sake_image::file::jpeg::consume::tests::other_shapes_are_not_measured)
/// - 後: 表と大きさと走査の始まり @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
fn head(data: &[u8]) -> Result<Head, Stop> {
    let mut head = Head::default();
    let mut parts: Vec<(u8, u8)> = Vec::new();
    let mut at = 2_usize;
    loop {
        let &[fill, marker] = span(data, at, 2)? else { return Err(Stop::Unmeasured) };
        if fill != 0xff {
            return Err(Stop::Unmeasured);
        }
        let &[high, low] = span(data, at.saturating_add(2), 2)? else { return Err(Stop::Unmeasured) };
        let length = usize::from(u16::from_be_bytes([high, low])).checked_sub(2).ok_or(Stop::Unmeasured)?;
        let body = span(data, at.saturating_add(4), length)?;
        at = at.saturating_add(4).saturating_add(length);
        match marker {
            0xc0 | 0xc1 => parts = framed(&mut head, body)?,
            0xc4 => tabled(&mut head, body)?,
            0xdd => {
                let &[high, low] = body else { return Err(Stop::Unmeasured) };
                head.interval = u32::from(u16::from_be_bytes([high, low]));
            }
            0xda => {
                scanned(&mut head, &parts, body)?;
                head.scan = u64::try_from(at).map_err(|_| Stop::Unmeasured)?;
                return Ok(head);
            }
            0xdb | 0xe0..=0xef | 0xfe => {}
            _ => return Err(Stop::Unmeasured),
        }
    }
}

/// 絵の見出しから、大きさと部品の細かさを読む。
///
/// # 契約
/// - 拒む: 8 ビットでない絵、部品が 1 つでも 3 つでもない絵は `Unmeasured` @test(sake_image::file::jpeg::consume::tests::other_shapes_are_not_measured)
/// - 後: 部品の番号と細かさ @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
/// - 変える: head の大きさ
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
pub(super) fn framed(head: &mut Head, body: &[u8]) -> Result<Vec<(u8, u8)>, Stop> {
    let (&[precision, h1, h0, w1, w0, count], rest) = body.split_first_chunk::<6>().ok_or(Stop::Unmeasured)?;
    if precision != 8 || !matches!(count, 1 | 3) {
        return Err(Stop::Unmeasured);
    }
    head.height = u32::from(u16::from_be_bytes([h1, h0]));
    head.across = u32::from(u16::from_be_bytes([w1, w0]));
    let parts: Vec<(u8, u8)> = rest.as_chunks::<3>().0.iter().take(usize::from(count)).map(|&[id, shape, _]| (id, shape)).collect();
    if parts.len() != usize::from(count) || head.height == 0 || head.across == 0 {
        return Err(Stop::Unmeasured);
    }
    Ok(parts)
}

/// ハフマン符号の表を読む。
///
/// # 契約
/// - 拒む: 壊れた表は `Unmeasured` @test(sake_image::file::jpeg::consume::tests::other_shapes_are_not_measured)
/// - 後: 番号の表を置きかえる @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
/// - 変える: head の表
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
pub(super) fn tabled(head: &mut Head, mut body: &[u8]) -> Result<(), Stop> {
    while let Some((&kind, rest)) = body.split_first() {
        let (counts, rest) = rest.split_first_chunk::<16>().ok_or(Stop::Unmeasured)?;
        let total = counts.iter().fold(0_usize, |total, &count| total.saturating_add(usize::from(count)));
        let (symbols, rest) = rest.split_at_checked(total).ok_or(Stop::Unmeasured)?;
        let tables = match kind >> 4 {
            0 => &mut head.plain,
            1 => &mut head.runs,
            _ => return Err(Stop::Unmeasured),
        };
        *tables.get_mut(usize::from(kind & 15)).ok_or(Stop::Unmeasured)? = Table { counts: *counts, symbols: symbols.to_vec() };
        body = rest;
    }
    Ok(())
}

/// 走査の見出しから、MCU の中身を決める。
///
/// # 契約
/// - 拒む: 全部の部品を順に含まない走査と、灰色・4:4:4・4:2:0 でない細かさは `Unmeasured` @test(sake_image::file::jpeg::consume::tests::other_shapes_are_not_measured)
/// - 後: MCU の数とブロックの表 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
/// - 変える: head
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
fn scanned(head: &mut Head, parts: &[(u8, u8)], body: &[u8]) -> Result<(), Stop> {
    let Some((&count, rest)) = body.split_first() else { return Err(Stop::Unmeasured) };
    let chosen = rest.as_chunks::<2>().0;
    if usize::from(count) != parts.len() || parts.is_empty() || chosen.len() < parts.len() {
        return Err(Stop::Unmeasured);
    }
    let shapes: Vec<u8> = parts.iter().map(|&(_, shape)| shape).collect();
    let (side, per_part): (u32, &[u32]) = match shapes.as_slice() {
        [_] => (8, &[1]),
        [0x11, 0x11, 0x11] => (8, &[1, 1, 1]),
        [0x22, 0x11, 0x11] => (16, &[4, 1, 1]),
        _ => return Err(Stop::Unmeasured),
    };
    head.context = side == 16;
    head.across = head.across.div_ceil(side);
    head.down = head.height.div_ceil(side);
    for ((&(id, _), &[chosen_id, tables]), &blocks) in parts.iter().zip(chosen).zip(per_part) {
        if id != chosen_id {
            return Err(Stop::Unmeasured);
        }
        for _ in 0..blocks {
            head.blocks.push((usize::from(tables >> 4), usize::from(tables & 15)));
        }
    }
    Ok(())
}

impl Bits {
    /// 次の 1 バイト。
    ///
    /// # 契約
    /// - 拒む: 届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: そのバイト @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn byte(&mut self, data: &[u8]) -> Result<u8, Stop> {
        let byte = usize::try_from(self.at).ok().and_then(|at| data.get(at)).copied().ok_or(Stop::More)?;
        self.at = self.at.saturating_add(1);
        Ok(byte)
    }

    /// 残りが 25 ビット以上になるまで足す。流れの終わりは印と同じに扱う。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More`、ビットが足りないまま印か終わりに当たれば `Cut` @test(sake_image::file::jpeg::consume::tests::a_cut_file_has_all_of_its_rows) @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 印の前まで足す @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 要る数はどの値でも
    fn fill(&mut self, data: &[u8], ended: bool, need: u32) -> Result<(), Stop> {
        while !self.marked && self.left < ENOUGH {
            match self.stuffed(data) {
                Ok(Some(byte)) => {
                    self.held = (self.held << 8) | u64::from(byte);
                    self.left = self.left.saturating_add(8);
                }
                Ok(None) => self.marked = true,
                Err(Stop::More) if ended => self.marked = true,
                Err(stop) => return Err(stop),
            }
        }
        if need > self.left { Err(Stop::Cut) } else { Ok(()) }
    }

    /// 走査の次の 1 バイト。印に当たれば `None`。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: `FF 00` は `FF` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn stuffed(&mut self, data: &[u8]) -> Result<Option<u8>, Stop> {
        let byte = self.byte(data)?;
        if byte == 0xff && self.byte(data)? != 0 {
            return Ok(None);
        }
        Ok(Some(byte))
    }

    /// 残りの先頭の `count` ビットの値。読み進めない。
    ///
    /// # 契約
    /// - 前: `count` は残り以下で 16 以下 @caller
    /// - 後: 上の桁から読んだ値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    ///
    /// 篩型で絞らない: 数はどの値でも
    fn peek(&self, count: u32) -> u32 {
        // 数は 16 以下。
        let mask = (1_u64 << count.min(16)).saturating_sub(1);
        let [a, b, c, d, ..] = ((self.held >> self.left.saturating_sub(count).min(63)) & mask).to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    /// `count` ビット読む。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 読んだ値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも
    fn take(&mut self, data: &[u8], ended: bool, count: u32) -> Result<u32, Stop> {
        if self.left < count {
            self.fill(data, ended, count)?;
        }
        let value = self.peek(count);
        self.left = self.left.saturating_sub(count);
        Ok(value)
    }

    /// `table` の符号を一つ読む。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More`、表に無い符号は `Unmeasured` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 符号の値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 表はどれでも
    fn symbol(&mut self, data: &[u8], ended: bool, table: &Table) -> Result<u8, Stop> {
        if self.left < LOOK {
            self.fill(data, ended, 0)?;
        }
        let mut length = 1;
        if self.left >= LOOK {
            let look = self.peek(LOOK);
            for length in 1..=LOOK {
                if let Some(symbol) = table.symbol(length, look >> LOOK.saturating_sub(length)) {
                    self.left = self.left.saturating_sub(length);
                    return Ok(symbol);
                }
            }
            length = LOOK.saturating_add(1);
        }
        let mut code = self.take(data, ended, length)?;
        loop {
            if let Some(symbol) = table.symbol(length, code) {
                return Ok(symbol);
            }
            if length >= 16 {
                return Err(Stop::Unmeasured);
            }
            code = (code << 1) | self.take(data, ended, 1)?;
            length = length.saturating_add(1);
        }
    }

    /// ブロックを一つ読み越える。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More`、壊れた符号は `Unmeasured` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 直流と交流の係数の後 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 表はどれでも
    pub(super) fn block(&mut self, data: &[u8], ended: bool, (plain, runs): (&Table, &Table), sink: &mut impl FnMut(u32, i32)) -> Result<(), Stop> {
        let size = self.symbol(data, ended, plain)?;
        if size > 16 {
            return Err(Stop::Unmeasured);
        }
        let value = if size > 0 { extended(self.take(data, ended, u32::from(size))?, u32::from(size)) } else { 0 };
        sink(0, value);
        let mut k = 1_u32;
        while k < 64 {
            let code = self.symbol(data, ended, runs)?;
            let (run, size) = (u32::from(code >> 4), u32::from(code & 15));
            if size == 0 {
                if run != 15 {
                    break;
                }
                k = k.saturating_add(16);
                continue;
            }
            k = k.saturating_add(run);
            sink(k, extended(self.take(data, ended, size)?, size));
            k = k.saturating_add(1);
        }
        Ok(())
    }

    /// 再開の印を越える。
    ///
    /// # 契約
    /// - 拒む: 印が届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::restart_markers_are_passed)
    /// - 後: 残りのビットを捨てて、印の後 @test(sake_image::file::jpeg::consume::tests::restart_markers_are_passed)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    pub(super) fn resume(&mut self, data: &[u8]) -> Result<(), Stop> {
        self.left = 0;
        if !self.marked {
            loop {
                if self.byte(data)? != 0xff {
                    continue;
                }
                let mut code = self.byte(data)?;
                while code == 0xff {
                    code = self.byte(data)?;
                }
                if code != 0 {
                    break;
                }
            }
        }
        self.marked = false;
        Ok(())
    }
}

/// `size` ビットの値 `raw` の表す数。上の桁が 0 なら負の数。
///
/// # 契約
/// - 後: -(2^size - 1) から 2^size - 1 @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
///
/// 篩型で絞らない: 値はどれでも
fn extended(raw: u32, size: u32) -> i32 {
    let raw = i64::from(raw);
    let half = 1_i64 << size.min(31).saturating_sub(1);
    let value = if raw < half { raw.saturating_sub(half.saturating_mul(2).saturating_sub(1)) } else { raw };
    match i32::try_from(value) {
        Ok(value) => value,
        Err(core::num::TryFromIntError { .. }) => 0,
    }
}

impl Consumed {
    /// 走査の見出しまで届いたか。
    ///
    /// # 契約
    /// - 後: 届けば `Ready`、足りなければ `More`、測っていない作りは `Unmeasured` @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more) @test(sake_image::file::jpeg::consume::tests::other_shapes_are_not_measured)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[must_use]
    pub fn headed(data: &[u8]) -> Reached {
        match head(data) {
            Ok(_) | Err(Stop::Unmeasured | Stop::Cut) => Reached::Ready,
            Err(Stop::More) => Reached::More,
        }
    }

    /// ファイルの先頭 `data` で、上から `rows` 行を解読できるまで進む。`ended` なら `data` の後に中身は無い。
    ///
    /// # 契約
    /// - 後: `Ready` なら求める行が解読できる。`More` なら MCU の切れ目で止まり、続きを足して呼び直せる @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    pub fn advance(&mut self, data: &[u8], ended: bool, rows: u32, shrink: Shrink) -> Reached {
        // 終わりの印の無いまま途中で切れた絵は、足りないビットを 0 にした絵の全部の行がある。
        let cut = |ended: bool| ended && head(data).is_ok() && !data.ends_with(&[0xff, 0xd9]);
        match self.walk(data, ended, rows, shrink) {
            Ok(()) => Reached::Ready,
            Err(Stop::Cut | Stop::More) if cut(ended) => Reached::Ready,
            Err(Stop::More) => Reached::More,
            Err(Stop::Unmeasured | Stop::Cut) => Reached::Unmeasured,
        }
    }

    /// いま解読できる、上からの行の数。見出しが届いていなければ 0。
    ///
    /// # 契約
    /// - 後: 前後の行を見る絵を元の大きさで解読するなら、次の MCU の行が無い下の 2 行を数えない。縮めて解読するなら色を広げないので、
    ///   解読した MCU の行は全て数える @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down) @test(sake_image::file::jpeg::consume::tests::a_shrunk_decode_needs_no_rows_below)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[must_use]
    pub fn ready(&self, data: &[u8], shrink: Shrink) -> u32 {
        let Ok(head) = head(data) else { return 0 };
        let whole = self.done.checked_div(head.across).absent(Absent::Empty, 0);
        if whole >= head.down {
            head.height
        } else if head.context && shrink == Shrink::Whole {
            whole.saturating_mul(16).saturating_sub(2)
        } else {
            whole.saturating_mul(head.side())
        }
    }

    /// [`Consumed::advance`] の中身。
    ///
    /// # 契約
    /// - 拒む: 届いていなければ `More`、測っていない作りは `Unmeasured` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 求める MCU の行まで解読する @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    fn walk(&mut self, data: &[u8], ended: bool, rows: u32, shrink: Shrink) -> Result<(), Stop> {
        let head = head(data)?;
        let rows = rows.min(head.height);
        let wanted = if rows == 0 {
            0
        } else if head.context && shrink == Shrink::Whole {
            (rows.saturating_add(1) / 16).saturating_add(1).min(head.down)
        } else {
            rows.div_ceil(head.side())
        };
        if self.done == 0 {
            self.bits = Bits { at: head.scan, ..Bits::default() };
        }
        while self.done < wanted.saturating_mul(head.across) {
            // MCU の途中で足りなくなれば、切れ目の読み手は変えずに返る。
            let mut bits = self.bits;
            if head.interval != 0 && self.done != 0 && self.done.is_multiple_of(head.interval) {
                bits.resume(data)?;
            }
            for &(plain, runs) in &head.blocks {
                let (Some(plain), Some(runs)) = (head.plain.get(plain), head.runs.get(runs)) else { return Err(Stop::Unmeasured) };
                bits.block(data, ended, (plain, runs), &mut |_, _| {})?;
            }
            self.bits = bits;
            self.done = self.done.saturating_add(1);
        }
        Ok(())
    }
}
