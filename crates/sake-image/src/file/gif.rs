//! GIF。
//!
//! 画素の読み方 (小さい塊の読み足し方と、壊れた符号の扱い) は Windows の読み手の順のまま (komodaru/kikizake の WICIMAGE.GIF.READ)。

#[cfg(test)]
mod tests;

use super::{Close, Fault, Picture, Reads, Rows, Unread};
use crate::{Depth, Format, Palette, Size};

/// 絵を置く順の、始まりの行と間隔。
const LACED: [(u32, usize); 4] = [(0, 8), (4, 8), (2, 4), (1, 2)];

/// 読む位置。
struct GifBytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> GifBytes<'a> {
    /// `count` バイト進む。
    ///
    /// # 契約
    /// - 拒む: データが足りなければ `None` @test(animations_match_the_measured_rules)
    /// - 後: 読んだバイト列 @test(animations_match_the_measured_rules)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数はどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<&[u8]>)]
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (part, _) = self.data.get(self.at..)?.split_at_checked(count)?;
        self.at = self.at.saturating_add(count);
        Some(part)
    }

    /// 1 バイト進む。
    ///
    /// # 契約
    /// - 拒む: データが無ければ `None` @test(animations_match_the_measured_rules)
    /// - 後: 読んだバイト @test(animations_match_the_measured_rules)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Option<u8>)]
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.data.get(self.at)?;
        self.at = self.at.saturating_add(1);
        Some(byte)
    }

    /// 旗の下の 3 ビットの大きさの色の表。`cut` は途中で終わるときの答え。
    ///
    /// # 契約
    /// - 拒む: 旗の上のビットが無ければ `Ok(None)`、途中で終われば `cut` @test(animations_match_the_measured_rules)
    /// - 後: 不透明な色の並び @test(animations_match_the_measured_rules)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 旗はどの値でも
    #[flux_rs::spec(fn(&mut Self, u8, Fault) -> Result<Option<Vec<u32>>, Fault>)]
    fn table(&mut self, flags: u8, cut: Fault) -> Result<Option<Vec<u32>>, Fault> {
        if flags & 0x80 == 0 {
            return Ok(None);
        }
        let count = 2_usize.wrapping_shl(u32::from(flags & 7));
        let given = self.take(count.wrapping_mul(3)).ok_or(cut)?;
        let mut colors = Vec::with_capacity(count);
        for &[red, green, blue] in given.as_chunks::<3>().0 {
            colors.push(u32::from_le_bytes([blue, green, red, 255]));
        }
        Ok(Some(colors))
    }

    /// 小さい塊の並びを飛ばす。
    ///
    /// # 契約
    /// - 後: 長さ 0 の塊の後か、ファイルの終わり @test(animations_match_the_measured_rules)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self))]
    fn skip(&mut self) {
        while let Some(count) = self.byte() {
            if count == 0 {
                return;
            }
            if self.take(usize::from(count)).is_none() {
                self.at = self.data.len();
            }
        }
    }
}

/// 拡張の塊。
#[derive(Clone, Copy, Debug)]
pub(super) enum Extension<'a> {
    /// 絵の扱い: 旗・待つ時間・透明な番目。
    Control([u8; 4]),
    /// ほかの拡張。
    Other {
        /// 種類。
        label: u8,
        /// 名乗りから終わりの印までの全て。
        raw: &'a [u8],
        /// 長さの付いた小さい塊の並び。終わりの印は除く。
        body: &'a [u8],
    },
}

/// 絵の区画。
#[derive(Clone, Debug)]
pub(super) struct Shot<'a> {
    /// 見出し。
    pub(super) head: [u8; 9],
    /// 絵の色の表。
    colors: Option<Vec<u32>>,
    /// 符号の初めの長さ。
    least: u8,
    /// 画素の小さい塊から、ファイルの終わりまで。
    data: &'a [u8],
}

/// ファイルに並ぶ区画。
#[derive(Clone, Debug)]
pub(super) enum Section<'a> {
    /// 拡張。
    Extension(Extension<'a>),
    /// 絵。
    Shot(Shot<'a>),
}

/// ファイルの見出しと区画。
#[derive(Clone, Debug)]
pub(super) struct Layout<'a> {
    /// 名乗りと画面の見出し。
    pub(super) head: [u8; 13],
    /// 全体の色の表。
    colors: Option<Vec<u32>>,
    /// 区画。
    pub(super) sections: Vec<Section<'a>>,
    /// 区画の終わり方。
    close: Close,
}

/// 繰り返しの回数を持つ応用の名前。
const LOOPS: [&[u8]; 2] = [b"NETSCAPE2.0", b"ANIMEXTS1.0"];

/// 小さい塊の並び `body` が、繰り返しの回数を持つ応用の拡張なら、その応用の名前の後。
///
/// # 契約
/// - 拒む: ほかの拡張は `None` @test(blocks_match_windows)
/// - 後: 名前の後の小さい塊の並び @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
#[flux_rs::spec(fn(u8, &[u8]) -> Option<&[u8]>)]
pub(super) fn loops(label: u8, body: &[u8]) -> Option<&[u8]> {
    let (name, rest) = body.strip_prefix(&[11])?.split_at_checked(11)?;
    if label == 0xff && LOOPS.contains(&name) { Some(rest) } else { None }
}

impl<'a> Layout<'a> {
    /// ファイルを終わりの印か、読み進められない所まで区画に分ける。
    ///
    /// # 契約
    /// - 拒む: 初めの絵より前で終わるか読み進められなければ、その答え @test(broken_animations_answer_as_windows) @test(files_stop_at_broken_sections)
    /// - 後: 絵が一つはある区画の並び。初めの絵より後で読み進められなければ、そこまで @test(files_stop_at_broken_sections)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&[u8]) -> Result<Self, Unread>)]
    pub(super) fn read(data: &'a [u8]) -> Result<Layout<'a>, Unread> {
        let mut reader = GifBytes { data, at: 0 };
        let head: [u8; 13] = reader.take(13).and_then(|head| head.try_into().ok()).ok_or(Fault::Short)?;
        let colors = reader.table(head.get(10).copied().unwrap_or(0), Fault::Short)?;
        let mut sections = Vec::new();
        let mut shown = false;
        let close = loop {
            match reader.section() {
                Ok(Ok(section)) => {
                    shown |= matches!(section, Section::Shot(_));
                    sections.push(section);
                }
                Ok(Err(close)) => break close,
                Err(fault) => break Close::Fault(fault),
            }
        };
        if shown {
            return Ok(Layout { head, colors, sections, close });
        }
        Err(match close {
            Close::Fault(fault) => fault.into(),
            Close::Trailer | Close::Broken => Fault::Nothing.into(),
        })
    }
}

/// GIF を読む。
///
/// # 契約
/// - 拒む: 初めの絵を読めなければ [`Layout::read`] の答え、初めの絵の辺が 0 か大きすぎれば `Overflow` @test(broken_animations_answer_as_windows)
/// - 後: 絵ごとの索引の絵。パレットは絵の表か全体の表 (どちらも無ければ黒と白) で、透明な番目は透明度 0。それと、全体の表に初めの絵の透明な番目を入れたパレットと、区画の終わり方 @test(animations_match_the_measured_rules) @test(files_tell_their_own_palette)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8]) -> Result<(Vec<Picture>, Option<Palette>, Close), Unread>)]
pub(super) fn read(data: &[u8]) -> Result<(Vec<Picture>, Option<Palette>, Close), Unread> {
    let layout = Layout::read(data)?;
    let ground = if layout.colors.is_some() { layout.head.get(11).copied().unwrap_or(0) } else { 0 };
    let global = layout.colors.unwrap_or_else(|| vec![0xff00_0000, 0xffff_ffff]);
    let mut pictures = Vec::new();
    let mut clear = None;
    let mut whole = None;
    for section in &layout.sections {
        match section {
            Section::Extension(Extension::Control([flags, _, _, index])) => clear = if flags & 1 == 1 { Some(*index) } else { None },
            Section::Extension(Extension::Other { .. }) => {}
            Section::Shot(shot) => {
                if pictures.is_empty() {
                    whole = shown(global.clone(), clear);
                }
                let picture = picture(shot, &global, ground, clear.take(), pictures.is_empty())?;
                pictures.push(picture);
            }
        }
    }
    Ok((pictures, whole, layout.close))
}

/// 透明な番目 `clear` の色の透明度を 0 にしたパレット。
///
/// # 契約
/// - 拒む: 色が 1 から 256 でなければ `None`
/// - 後: `clear` の色だけ透明度が 0。番目が色の外なら色のまま @test(animations_match_the_measured_rules) @test(files_tell_their_own_palette)
///
/// 篩型で絞らない: 番目はどの値でも
#[flux_rs::spec(fn(Vec<u32>, Option<u8>) -> Option<Palette>)]
fn shown(mut colors: Vec<u32>, clear: Option<u8>) -> Option<Palette> {
    if let Some(color) = clear.and_then(|index| colors.get_mut(usize::from(index))) {
        *color &= 0x00ff_ffff;
    }
    Palette::custom(colors)
}

impl<'a> GifBytes<'a> {
    /// 次の区画。間の 0 は読み飛ばす。
    ///
    /// # 契約
    /// - 拒む: 印の前と絵の見出しの途中で終われば `Short`、絵の色の表から符号の長さまでで終わるか長さが 8 を超えれば `Argument`、拡張の途中は [`GifBytes::extension`] @test(broken_animations_answer_as_windows) @test(files_stop_at_broken_sections)
    /// - 後: 区画。終わりの印か知らない印なら、その終わり方 @test(files_stop_at_broken_sections)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<Result<Section, Close>, Fault>)]
    fn section(&mut self) -> Result<Result<Section<'a>, Close>, Fault> {
        let mut start = self.at;
        let mut mark = self.byte().ok_or(Fault::Short)?;
        while mark == 0 {
            start = self.at;
            mark = self.byte().ok_or(Fault::Short)?;
        }
        match mark {
            0x21 => Ok(Ok(Section::Extension(self.extension(start)?))),
            0x2c => {
                let head = self.take(9).and_then(|head| <[u8; 9]>::try_from(head).ok()).ok_or(Fault::Short)?;
                let [.., flags] = head;
                let colors = self.table(flags, Fault::Argument)?;
                let least = self.byte().filter(|least| *least <= 8).ok_or(Fault::Argument)?;
                let data = self.data.get(self.at..).unwrap_or(&[]);
                self.skip();
                Ok(Ok(Section::Shot(Shot { head, colors, least, data })))
            }
            0x3b => Ok(Err(Close::Trailer)),
            _ => Ok(Err(Close::Broken)),
        }
    }

    /// 拡張。`start` は名乗りの位置。
    ///
    /// # 契約
    /// - 拒む: 種類・小さい塊の長さ・応用の名前・繰り返しの初めの塊の一バイト目で終われば `Short`、絵の扱いの長さで終われば `Range`、ほかの途中で終われば `Argument` @test(files_stop_at_broken_sections)
    /// - 後: 絵の扱いは長さを見ずに 4 バイトを読み、終わりの印は次の区画の前の 0 として残す。ほかは終わりの印まで。回数の塊の無い繰り返しは、その 0 の後の小さい塊の並びの終わりまで @test(animations_match_the_measured_rules) @test(files_stop_at_broken_sections)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読み進めた後で止まる
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Extension, Fault>)]
    fn extension(&mut self, start: usize) -> Result<Extension<'a>, Fault> {
        let label = self.byte().ok_or(Fault::Short)?;
        if label == 0xf9 {
            self.byte().ok_or(Fault::Range)?;
            let block = self.take(4).and_then(|block| <[u8; 4]>::try_from(block).ok()).ok_or(Fault::Argument)?;
            let [flags, low, high, index] = block;
            return Ok(Extension::Control([flags, low, high, index]));
        }
        let first = self.at;
        loop {
            let count = self.byte().ok_or(Fault::Short)?;
            if count == 0 {
                // 回数の塊の無い繰り返しは、初めの 0 を終わりの印と見ない。
                let named = self.data.get(first..self.at.saturating_sub(1)).unwrap_or(&[]);
                if loops(label, named).is_some_and(<[u8]>::is_empty) {
                    continue;
                }
                break;
            }
            let named = self.data.get(first..self.at.saturating_sub(1)).unwrap_or(&[]);
            // 応用の名前と、繰り返しの初めの塊の一バイト目は、飛ばさずに読む。
            let names = label == 0xff && named.is_empty() && count == 11;
            let bare = self.at >= self.data.len() && loops(label, named).is_some_and(<[u8]>::is_empty);
            self.take(usize::from(count)).ok_or(if names || bare { Fault::Short } else { Fault::Argument })?;
        }
        let body = self.data.get(first..self.at.saturating_sub(1)).unwrap_or(&[]);
        Ok(Extension::Other { label, raw: self.data.get(start..self.at).unwrap_or(&[]), body })
    }
}

/// 絵の区画の絵。
///
/// # 契約
/// - 拒む: 初めの絵の辺が 0 か大きすぎれば `Overflow`。透明な番目のある絵の画素を読み進められなければ `Unmeasured` @test(broken_animations_answer_as_windows)
/// - 後: 一つの絵。画素を読み進められなければ、画素を写すときの答えを持つ @test(broken_animations_answer_as_windows)
///
/// 篩型で絞らない: 区画はどれでも (拒む)
#[flux_rs::spec(fn(&Shot, &[u32], u8, Option<u8>, bool) -> Result<Picture, Unread>)]
fn picture(shot: &Shot<'_>, global: &[u32], ground: u8, clear: Option<u8>, first: bool) -> Result<Picture, Unread> {
    let [_, _, _, _, w0, w1, h0, h1, flags] = shot.head;
    let size = Size { width: u32::from(u16::from_le_bytes([w0, w1])), height: u32::from(u16::from_le_bytes([h0, h1])) };
    if first && (size.width == 0 || size.width > 0x1fff_fc00_u32.checked_div(size.height).unwrap_or(0)) {
        return Err(Fault::Overflow.into());
    }
    let colors = shot.colors.clone().unwrap_or_else(|| global.to_vec());
    let pixels = rows(shot.data, shot.least, size, flags & 0x40 != 0, ground);
    if pixels.is_err() && clear.is_some() {
        return Err(Unread::Unmeasured);
    }
    Ok(Picture { size, format: Format::Index(Depth::Eight), resolution: [96.0; 2], palette: shown(colors, clear), pixels, reads: Reads::Blocks { groups: None } })
}

/// 絵の画素の行。
///
/// # 契約
/// - 拒む: 符号の長さが 8 を超えれば `Memory`、読み進められなければ `Pixels` @test(broken_animations_answer_as_windows)
/// - 後: 組み込んだ順の絵は上からの順に戻した行。符号の長さが 1 なら全て `ground` @test(animations_match_the_measured_rules)
///
/// 篩型で絞らない: データはどのバイト列でも (拒む)
#[flux_rs::spec(fn(&[u8], u8, Size, bool, u8) -> Result<Rows, Fault>)]
fn rows(data: &[u8], least: u8, size: Size, laced: bool, ground: u8) -> Result<Rows, Fault> {
    let len = usize::from(u16::try_from(size.width).map_err(|_| Fault::Pixels)?);
    let mut lines = Lines::new(data, least, size.width)?;
    let mut rows = Rows::new(vec![if least == 1 { ground } else { 0 }; len]);
    if len == 0 {
        return Ok(rows);
    }
    let mut order = Vec::new();
    if laced {
        for (start, step) in LACED {
            order.extend((start..size.height).step_by(step));
        }
    } else {
        order.extend(0..size.height);
    }
    for y in order {
        let mut row = vec![0; len];
        let more = lines.next(&mut row)?;
        if least != 1 {
            rows.put(y, row);
        }
        if !more {
            // データが尽きた後の行は全て 0。
            break;
        }
    }
    Ok(rows)
}

/// 表の一つの行: 前の符号と、その符号の並びの長さ (1 を引いた数) と、終わりのバイト。
#[derive(Clone, Copy, Debug, Default)]
struct Entry {
    before: u16,
    length: u16,
    last: u8,
}

/// LZW の読み手。
struct Lzw {
    /// 初めの符号の長さ。
    least: u32,
    /// 表を空にする符号。
    clear: u16,
    /// 初めのバイトの、使ったビットの数。
    used: u32,
    /// 今の符号の長さ。
    width: u32,
    /// 符号が長くなる番目。
    limit: u32,
    /// 次に足す番目。
    next: u16,
    /// 前の行に収まらなかった並びの、残りの長さ。
    pending: usize,
    table: Vec<Entry>,
}

/// 読み進めた数。
struct Moved {
    /// 読んだバイト。
    read: usize,
    /// 書いた画素。
    wrote: usize,
}

impl Lzw {
    /// 初めの符号の長さから作る。
    ///
    /// # 契約
    /// - 拒む: 8 を超えれば `Memory` @test(broken_animations_answer_as_windows)
    /// - 後: 根だけの表。2 より短い長さは 2 @test(animations_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 長さはどの値でも (拒む)
    #[flux_rs::spec(fn(u8) -> Result<Self, Fault>)]
    fn new(least: u8) -> Result<Lzw, Fault> {
        if least > 8 {
            return Err(Fault::Memory);
        }
        let least = u32::from(least.max(2));
        let clear = 1_u16.wrapping_shl(least);
        // 番目 4096 は、表が一杯になった後に書き続ける場所。
        let mut table = vec![Entry::default(); 4097];
        for (entry, last) in table.iter_mut().zip(0..=0xff_u8).take(usize::from(clear)) {
            entry.last = last;
        }
        Ok(Lzw { least, clear, used: 0, width: least.wrapping_add(1), limit: 2_u32.wrapping_shl(least), next: clear.wrapping_add(1), pending: 0, table })
    }

    /// 表の行。
    ///
    /// # 契約
    /// - 後: `code` 番目の行。表の外は空の行 @test(animations_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[flux_rs::spec(fn(&Self, u16) -> Entry)]
    fn entry(&self, code: u16) -> Entry {
        self.table.get(usize::from(code)).copied().unwrap_or_default()
    }

    /// 前の行に収まらなかった並びの残りを書く。
    ///
    /// # 契約
    /// - 後: 書いた数。残りが `out` より長ければ、その分は残る @test(animations_match_the_measured_rules)
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: 置き場の長さはどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut [u8]) -> usize)]
    fn finish(&mut self, out: &mut [u8]) -> usize {
        if self.pending == 0 {
            return 0;
        }
        let wrote = self.pending.min(out.len());
        let mut code = self.entry(self.next).before;
        for at in (0..self.pending).rev() {
            let entry = self.entry(code);
            if let Some(slot) = out.get_mut(at) {
                *slot = entry.last;
            }
            code = entry.before;
        }
        self.pending = self.pending.saturating_sub(wrote);
        wrote
    }

    /// 次の符号。
    ///
    /// # 契約
    /// - 拒む: 符号のバイトが揃わなければ `None` @test(animations_match_the_measured_rules)
    /// - 後: 符号と、読み終えたバイトの数 @test(animations_match_the_measured_rules)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: データはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Option<(u16, usize)>)]
    fn code(&mut self, data: &[u8]) -> Option<(u16, usize)> {
        let end = self.used.wrapping_add(self.width);
        let mut word = 0_u32;
        for shift in 0..end.div_ceil(8) {
            word |= u32::from(*data.get(usize::try_from(shift).ok()?)?).wrapping_shl(shift.wrapping_mul(8));
        }
        let [low, high, _, _] = (word.wrapping_shr(self.used) & 1_u32.wrapping_shl(self.width).wrapping_sub(1)).to_le_bytes();
        let bytes = usize::try_from(end >> 3).ok()?;
        self.used = end & 7;
        Some((u16::from_le_bytes([low, high]), bytes))
    }

    /// 符号の並びを書き、表に行を足す。
    ///
    /// # 契約
    /// - 後: 書いた画素の数。`out` に収まらない分は残りとして覚える @test(animations_match_the_measured_rules)
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: 符号はどの値でも (表の外は次の番目とみなす)
    #[flux_rs::spec(fn(&mut Self, u16, &mut [u8]) -> usize)]
    fn string(&mut self, code: u16, out: &mut [u8]) -> usize {
        let code = if code <= self.next {
            code
        } else if self.next == self.clear.wrapping_add(1) {
            code & self.clear.wrapping_sub(1)
        } else {
            self.next
        };
        let entry = self.entry(code);
        let length = usize::from(entry.length);
        let mut first = entry.last;
        let mut before = entry.before;
        for at in (0..length).rev() {
            let entry = self.entry(before);
            first = entry.last;
            if let Some(slot) = out.get_mut(at) {
                *slot = entry.last;
            }
            before = entry.before;
        }
        if let Some(entry) = self.table.get_mut(usize::from(self.next)) {
            entry.last = first;
        }
        // 次の番目そのものの符号なら、今決めたばかりの初めのバイトで終わる。
        let last = self.entry(code).last;
        if let Some(slot) = out.get_mut(length) {
            *slot = last;
        }
        let whole = length.saturating_add(1);
        self.pending = whole.saturating_sub(out.len());
        if self.next < 0x1000 {
            self.next = self.next.wrapping_add(1);
            if u32::from(self.next) == self.limit && self.width < 12 {
                self.limit = self.limit.wrapping_mul(2);
                self.width = self.width.wrapping_add(1);
            }
        }
        if let Some(added) = self.table.get_mut(usize::from(self.next)) {
            *added = Entry { before: code, length: entry.length.wrapping_add(1) & 0xfff, last: 0 };
        }
        whole.min(out.len())
    }

    /// `out` が埋まるか、符号が尽きるか、終わりの符号まで読む。
    ///
    /// # 契約
    /// - 後: 読んだバイトと書いた画素の数 @test(animations_match_the_measured_rules)
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: データはどのバイト列でも
    #[flux_rs::spec(fn(&mut Self, &[u8], &mut [u8]) -> Moved)]
    fn expand(&mut self, data: &[u8], out: &mut [u8]) -> Moved {
        let mut read = 0_usize;
        let mut wrote = self.finish(out);
        while wrote < out.len() {
            let Some((code, bytes)) = self.code(data.get(read..).unwrap_or(&[])) else { break };
            read = read.saturating_add(bytes);
            if code & !1 == self.clear {
                // 終わりの符号も、表を空にする。
                self.next = self.clear.wrapping_add(1);
                self.width = self.least.wrapping_add(1);
                self.limit = 1_u32.wrapping_shl(self.width);
                if code != self.clear {
                    break;
                }
                continue;
            }
            let wrote_now = self.string(code, out.get_mut(wrote..).unwrap_or(&mut []));
            wrote = wrote.saturating_add(wrote_now);
        }
        Moved { read, wrote }
    }
}

/// 一行ずつ読む読み手。
struct Lines<'a> {
    file: &'a [u8],
    /// 次の小さい塊の位置。
    at: usize,
    ended: bool,
    /// 読み込んだが解いていないバイト。
    held: Vec<u8>,
    /// 一度に読み込む量。
    enough: usize,
    lzw: Lzw,
}

impl<'a> Lines<'a> {
    /// 符号の長さの後のデータから作る。
    ///
    /// # 契約
    /// - 拒む: [`Lzw::new`] の拒むもの
    /// - 後: 何も読んでいない読み手 @test(animations_match_the_measured_rules)
    ///
    /// 篩型で絞らない: データはどのバイト列でも
    #[flux_rs::spec(fn(&[u8], u8, u32) -> Result<Self, Fault>)]
    fn new(file: &'a [u8], least: u8, width: u32) -> Result<Lines<'a>, Fault> {
        let enough = usize::try_from((width.max(12000) / 3).wrapping_mul(2).saturating_sub(256)).map_err(|_| Fault::Pixels)?;
        Ok(Lines { file, at: 0, ended: false, held: Vec::new(), enough, lzw: Lzw::new(least)? })
    }

    /// 小さい塊を、量が足りるか終わりまで読み込む。
    ///
    /// # 契約
    /// - 後: 揃わない塊に当たれば `false` で、その長さのバイトだけを読み捨てている @test(broken_animations_answer_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    fn refill(&mut self) -> bool {
        while !self.ended && self.held.len() < self.enough {
            let count = self.file.get(self.at).copied().unwrap_or(0);
            if count == 0 {
                self.ended = true;
                return true;
            }
            self.at = self.at.saturating_add(1);
            let end = self.at.saturating_add(usize::from(count));
            let Some(part) = self.file.get(self.at..end) else { return false };
            self.held.extend_from_slice(part);
            self.at = end;
        }
        true
    }

    /// 次の一行を `row` (全て 0) に書く。
    ///
    /// # 契約
    /// - 拒む: 3 バイト以上を持っていて読み進められなければ `Pixels` @test(broken_animations_answer_as_windows)
    /// - 後: 届かない画素は 0 のまま。後の行も全て 0 と決まれば `false` @test(animations_match_the_measured_rules)
    /// - 変える: self, row
    /// - 失敗: 変えうる self, row — 途中まで書いた後で止まる
    ///
    /// 篩型で絞らない: 行の長さはどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut [u8]) -> Result<bool, Fault>)]
    fn next(&mut self, row: &mut [u8]) -> Result<bool, Fault> {
        let mut done = 0_usize;
        loop {
            if self.held.len() < 3 && !self.refill() {
                return Ok(true);
            }
            // ここで空なら、塊は尽きている。
            if self.held.is_empty() {
                return Ok(false);
            }
            let Some(rest) = row.get_mut(done..) else { return Ok(true) };
            let Moved { read, wrote } = self.lzw.expand(&self.held, rest);
            if read == 0 && wrote == 0 {
                return if self.held.len() >= 3 { Err(Fault::Pixels) } else { Ok(!self.ended) };
            }
            self.held.drain(..read);
            done = done.saturating_add(wrote);
            if done >= row.len() {
                return Ok(true);
            }
        }
    }
}
