//! GIF。
//!
//! 画素の符号の展開は weezl。表に無い符号のある壊れた絵は、画素を読めない。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use super::{Close, Fault, Picture, Reads, Rows, Unread};
use crate::{Depth, Format, Palette, Size};
use weezl::decode::Decoder;
use weezl::{BitOrder, LzwStatus};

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
    pub(super) fn read(data: &'a [u8]) -> Result<Layout<'a>, Unread> {
        let mut reader = GifBytes { data, at: 0 };
        let head: [u8; 13] = reader.take(13).and_then(|head| head.try_into().ok()).ok_or(Fault::Short)?;
        let colors = reader.table(head[10], Fault::Short)?;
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
pub(super) fn read(data: &[u8]) -> Result<(Vec<Picture>, Option<Palette>, Close), Unread> {
    let layout = Layout::read(data)?;
    let ground = if layout.colors.is_some() { layout.head[11] } else { 0 };
    let global = layout.colors.absent_with(Absent::Omitted, || vec![0xff00_0000, 0xffff_ffff]);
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
                let data = self.data.get(self.at..).absent(Absent::PastEnd, &[]);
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
                let named = self.data.get(first..self.at.saturating_sub(1)).absent(Absent::PastEnd, &[]);
                if loops(label, named).is_some_and(<[u8]>::is_empty) {
                    continue;
                }
                break;
            }
            let named = self.data.get(first..self.at.saturating_sub(1)).absent(Absent::PastEnd, &[]);
            // 応用の名前と、繰り返しの初めの塊の一バイト目は、飛ばさずに読む。
            let names = label == 0xff && named.is_empty() && count == 11;
            let bare = self.at >= self.data.len() && loops(label, named).is_some_and(<[u8]>::is_empty);
            self.take(usize::from(count)).ok_or(if names || bare { Fault::Short } else { Fault::Argument })?;
        }
        let body = self.data.get(first..self.at.saturating_sub(1)).absent(Absent::PastEnd, &[]);
        Ok(Extension::Other { label, raw: self.data.get(start..self.at).absent(Absent::PastEnd, &[]), body })
    }
}

/// 絵の区画の絵。
///
/// # 契約
/// - 拒む: 初めの絵の辺が 0 か大きすぎれば `Overflow`。透明な番目のある絵の画素を読み進められなければ `Unmeasured` @test(broken_animations_answer_as_windows)
/// - 後: 一つの絵。画素を読み進められなければ、画素を写すときの答えを持つ @test(broken_animations_answer_as_windows)
///
/// 篩型で絞らない: 区画はどれでも (拒む)
fn picture(shot: &Shot<'_>, global: &[u32], ground: u8, clear: Option<u8>, first: bool) -> Result<Picture, Unread> {
    let [_, _, _, _, w0, w1, h0, h1, flags] = shot.head;
    let size = Size { width: u32::from(u16::from_le_bytes([w0, w1])), height: u32::from(u16::from_le_bytes([h0, h1])) };
    if first && (size.width == 0 || size.width > 0x1fff_fc00_u32.checked_div(size.height).absent(Absent::DividedByZero, 0)) {
        return Err(Fault::Overflow.into());
    }
    let colors = shot.colors.clone().absent_with(Absent::Omitted, || global.to_vec());
    let pixels = rows(shot.data, shot.least, size, flags & 0x40 != 0, ground);
    if pixels.is_err() && clear.is_some() {
        return Err(Unread::Unmeasured);
    }
    Ok(Picture { size, format: Format::Index(Depth::Eight), resolution: [96.0; 2], palette: shown(colors, clear), pixels, reads: Reads::Blocks { groups: None } })
}

/// 絵の画素の行。
///
/// # 契約
/// - 拒む: 符号の長さが 8 を超えれば `Memory`、行が揃う前に表に無い符号があれば `Pixels` @test(broken_animations_answer_as_windows) @test(codes_outside_the_table_are_refused)
/// - 後: 組み込んだ順の絵は上からの順に戻した行。小さい塊が尽きた後の画素は 0。符号の長さが 1 なら全て `ground` @test(animations_match_the_measured_rules)
/// - 後: 行が揃う前に長さの足りない小さい塊に届けば、読んだ行は組み込む順で一つ後の行に入る @test(sake::guests wicgifcut::the_default_host_matches_windows)
///
/// 篩型で絞らない: データはどのバイト列でも (拒む)
fn rows(data: &[u8], least: u8, size: Size, laced: bool, ground: u8) -> Result<Rows, Fault> {
    let len = usize::from(u16::try_from(size.width).map_err(|_| Fault::Pixels)?);
    if least > 8 {
        return Err(Fault::Memory);
    }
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
    let mut lines = Lines::new(data, least);
    let mut read = Vec::new();
    for _ in &order {
        let mut row = vec![0; len];
        let more = lines.next(&mut row)?;
        if least != 1 {
            read.push(row);
        }
        if !more {
            // データが尽きた後の行は全て 0。
            break;
        }
    }
    // 小さい塊がファイルの終わりで切れれば、読んだ行は組み込む順で一つ後の行に入り、初めの行は 0 で、最後の行の次に当たる行は無くなる。
    for (y, row) in order.into_iter().skip(usize::from(lines.cut)).zip(read) {
        rows.put(y, row);
    }
    Ok(rows)
}

/// 一行ずつ読む読み手。
struct Lines<'a> {
    /// まだ渡していない小さい塊の並び。
    blocks: &'a [u8],
    /// 今の小さい塊の、展開していないバイト。
    held: &'a [u8],
    lzw: Decoder,
    /// 小さい塊の長さがデータの残りより大きい所まで読んだ。
    cut: bool,
}

impl<'a> Lines<'a> {
    /// 符号の長さの後のデータから作る。2 より短い長さは 2。
    ///
    /// # 契約
    /// - 後: 何も読んでいない読み手 @test(animations_match_the_measured_rules)
    ///
    /// 篩型で絞らない: データはどのバイト列でも、長さは呼ぶ側が 8 以下にしている
    fn new(blocks: &'a [u8], least: u8) -> Lines<'a> {
        Lines { blocks, held: &[], lzw: Decoder::new(BitOrder::Lsb, least.max(2)), cut: false }
    }

    /// 次の小さい塊を手元に置く。長さ 0 の塊、ファイルの終わり、途中で切れた塊の後は無い。
    ///
    /// # 契約
    /// - 後: 塊を置けたら `true` @test(broken_animations_answer_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: データはどのバイト列でも
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    fn refill(&mut self) -> bool {
        let Some((&count, rest)) = self.blocks.split_first().filter(|(count, _)| **count != 0) else { return false };
        let Some((part, rest)) = rest.split_at_checked(usize::from(count)) else {
            self.cut = true;
            return false;
        };
        self.held = part;
        self.blocks = rest;
        true
    }

    /// 次の一行を `row` (全て 0) に書く。
    ///
    /// # 契約
    /// - 拒む: 行が揃う前に表に無い符号があれば `Pixels` @test(codes_outside_the_table_are_refused)
    /// - 後: 届かない画素は 0 のまま。後の行も全て 0 と決まれば `false` @test(animations_match_the_measured_rules)
    /// - 変える: self, row
    /// - 失敗: 変えうる self, row — 途中まで書いた後で止まる
    ///
    /// 篩型で絞らない: 行の長さはどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut [u8]) -> Result<bool, Fault>)]
    fn next(&mut self, row: &mut [u8]) -> Result<bool, Fault> {
        let mut done = 0_usize;
        while let Some(rest) = row.get_mut(done..).filter(|rest| !rest.is_empty()) {
            let step = self.lzw.decode_bytes(self.held, rest);
            self.held = self.held.get(step.consumed_in..).absent(Absent::PastEnd, &[]);
            done = done.saturating_add(step.consumed_out);
            match step.status {
                Ok(LzwStatus::Ok) => {}
                // 手元のバイトを使い切った。
                Ok(LzwStatus::NoProgress) => {
                    if !self.held.is_empty() || !self.refill() {
                        return Ok(false);
                    }
                }
                // 終わりの符号。
                Ok(LzwStatus::Done) => return Ok(false),
                Err(_) if done >= row.len() => return Ok(true),
                Err(_) => return Err(Fault::Pixels),
            }
        }
        Ok(true)
    }
}
