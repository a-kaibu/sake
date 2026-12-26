//! 途中で切れた、段階の無い JPEG を、Windows の読み手と同じ絵になる JPEG に直す。
//!
//! Windows の読み手 (libjpeg) は、足りないビットを 0 として途中の MCU を解読し、続く MCU の係数を全部 0 にする (灰色)。zune は違う
//! 絵を作るので、その係数を自前で解読して、こちらの表で書き直した全体の JPEG を zune に渡す。段階の無い 8 ビットの、1 つの走査の
//! 灰色と 3 部品の絵が対象で、終わりの印のあるファイルは直さない。

use super::consume::{Bits, Head, Stop, Table, framed, span, tabled};

#[cfg(test)]
mod tests;

/// 足りない所に足す 0 のバイト数。一つの MCU が読む分より多い。
const ZEROS: usize = 8192;
/// 直流の差の区分の数。
const DC_SIZES: u8 = 16;
/// 交流の係数の区分の数。
const AC_SIZES: u8 = 15;

/// 走査を読むのに要る、見出しの中身。
struct Scan {
    head: Head,
    /// MCU の中のブロックごとの、部品の番号と直流と交流の表の番号。
    blocks: Vec<(usize, usize, usize)>,
    /// MCU の数。
    count: u32,
    /// 表と再開の間隔の塊を除いた、走査の見出しまでのバイトと、走査の見出し。
    kept: Vec<u8>,
    /// 走査の始まり。
    start: usize,
}

/// `at` から始まる塊の、印と、長さの語の後の中身と、終わりの位置。
///
/// # 契約
/// - 拒む: 塊の印でない所と、途中で切れた塊は `None` @test(sake_image::file::jpeg::cut::tests::files_that_need_no_repair_are_left_alone)
/// - 後: 塊の印と中身と終わり @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
fn segment(data: &[u8], at: usize) -> Option<(u8, &[u8], usize)> {
    let [lead, marker, high, low] = *data.get(at..)?.first_chunk::<4>()?;
    if lead != 0xff {
        return None;
    }
    let length = usize::from(u16::from_be_bytes([high, low])).checked_sub(2)?;
    let start = at.checked_add(4)?;
    Some((marker, span(data, start, length).ok()?, start.checked_add(length)?))
}

/// 走査の見出しまで読む。
///
/// # 契約
/// - 拒む: 読まない作りは `None` @test(sake_image::file::jpeg::cut::tests::files_that_need_no_repair_are_left_alone)
/// - 後: 表と走査の始まり @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
fn scan(data: &[u8]) -> Option<Scan> {
    let mut head = Head::default();
    let mut parts: Vec<(u8, u8)> = Vec::new();
    let mut kept = data.get(..2)?.to_vec();
    let mut at = 2_usize;
    let (mut marker, mut body, mut end) = segment(data, at)?;
    while marker != 0xda {
        let whole = data.get(at..end)?;
        match marker {
            0xc0 | 0xc1 => {
                parts = framed(&mut head, body).ok()?;
                kept.extend_from_slice(whole);
            }
            0xc4 => tabled(&mut head, body).ok()?,
            0xdd => head.interval = u32::from(u16::from_be_bytes(body.try_into().ok()?)),
            0xdb | 0xe0..=0xef | 0xfe => kept.extend_from_slice(whole),
            _ => return None,
        }
        at = end;
        (marker, body, end) = segment(data, at)?;
    }
    laid(head, &parts, body, kept, end)
}

/// 走査の見出し `body` から、MCU の中身を決める。
///
/// # 契約
/// - 拒む: 全部の部品を順に含まない走査と壊れた細かさは `None` @test(sake_image::file::jpeg::cut::tests::files_that_need_no_repair_are_left_alone)
/// - 後: MCU の数とブロックの表と、表の番号を 0 にした走査の見出し @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
fn laid(head: Head, parts: &[(u8, u8)], body: &[u8], mut kept: Vec<u8>, start: usize) -> Option<Scan> {
    let (&count, rest) = body.split_first()?;
    let (chosen, spectrum) = rest.as_chunks::<2>().0.get(..parts.len()).zip(rest.get(parts.len().checked_mul(2)?..))?;
    if usize::from(count) != parts.len() || parts.is_empty() {
        return None;
    }
    let sampling: Vec<(u32, u32)> = parts.iter().map(|&(_, shape)| (u32::from(shape >> 4), u32::from(shape & 15))).collect();
    if sampling.iter().any(|&(across, down)| !(1..=4).contains(&across) || !(1..=4).contains(&down)) {
        return None;
    }
    let finest = (sampling.iter().map(|&(across, _)| across).max()?, sampling.iter().map(|&(_, down)| down).max()?);
    // 部品が一つの走査は、MCU が一つのブロックで、部品の大きさのブロックを順に持つ。
    let (side, per) = if parts.len() == 1 { ((8, 8), vec![1]) } else { ((finest.0.checked_mul(8)?, finest.1.checked_mul(8)?), sampling.iter().map(|&(across, down)| across.saturating_mul(down)).collect()) };
    let total = head.across.div_ceil(side.0).checked_mul(head.height.div_ceil(side.1))?;
    let length = u16::try_from(body.len().checked_add(2)?).ok()?;
    kept.extend_from_slice(&[0xff, 0xc4]);
    kept.extend_from_slice(&tables()?);
    kept.extend_from_slice(&[0xff, 0xda]);
    kept.extend_from_slice(&length.to_be_bytes());
    kept.push(count);
    let mut blocks = Vec::new();
    for (part, ((&(id, _), &[chosen_id, selectors]), &number)) in parts.iter().zip(chosen).zip(&per).enumerate() {
        if id != chosen_id {
            return None;
        }
        kept.extend_from_slice(&[chosen_id, 0]);
        for _ in 0..number {
            blocks.push((part, usize::from(selectors >> 4), usize::from(selectors & 15)));
        }
    }
    kept.extend_from_slice(spectrum);
    Some(Scan { head, blocks, count: total, kept, start })
}

/// 書き直す走査の表の塊 (長さの語から)。直流は 16 区分の 5 ビットの符号、交流は (飛ばす数、区分) の 240 通りの 8 ビットの符号。
///
/// # 契約
/// - 後: 直流と交流の 0 番の表 @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
///
/// 篩型で絞らない: 引数は無い
fn tables() -> Option<Vec<u8>> {
    let mut body = vec![0x00];
    body.extend_from_slice(&[0, 0, 0, 0, DC_SIZES, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    body.extend(0..DC_SIZES);
    body.push(0x10);
    body.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, AC_SIZES.checked_mul(16)?, 0, 0, 0, 0, 0, 0, 0, 0]);
    for size in 0..AC_SIZES {
        body.extend((0..16_u8).map(|run| (run << 4) | size));
    }
    let mut out = u16::try_from(body.len().checked_add(2)?).ok()?.to_be_bytes().to_vec();
    out.append(&mut body);
    Some(out)
}

/// 走査の中身の終わり。再開の印でない印か、ファイルの終わり。
///
/// # 契約
/// - 後: `start` 以上でファイルの長さ以下 @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
///
/// 篩型で絞らない: ファイルはどのバイト列でも
fn scan_end(data: &[u8], start: usize) -> usize {
    let mut at = start;
    while let Some(&byte) = data.get(at) {
        if byte == 0xff {
            match data.get(at.saturating_add(1)) {
                Some(&(0 | 0xd0..=0xd7 | 0xff)) => {}
                Some(_) | None => return at,
            }
        }
        at = at.saturating_add(1);
    }
    data.len()
}

/// 走査のビットを書く。
#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    held: u64,
    count: u32,
}

impl Writer {
    /// `value` の下の `length` ビット (32 以下) を書く。
    ///
    /// # 契約
    /// - 後: バイトの境まで進んだ分を出力に足し、`FF` の後に 0 を足す @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はどれでも
    fn put(&mut self, value: u32, length: u32) {
        let length = length.min(32);
        let mask = (1_u64 << length).saturating_sub(1);
        self.held = (self.held << length) | (u64::from(value) & mask);
        self.count = self.count.saturating_add(length);
        while self.count >= 8 {
            self.count = self.count.saturating_sub(8);
            let [byte, ..] = (self.held >> self.count).to_le_bytes();
            self.out.push(byte);
            if byte == 0xff {
                self.out.push(0);
            }
        }
    }

    /// 数 `value` の区分と、区分のビットで表す値。
    ///
    /// # 契約
    /// - 後: 区分のビットの上の桁が 0 なら負の数 @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
    ///
    /// 篩型で絞らない: 数はどれでも
    const fn sized(value: i32) -> (u32, u32) {
        let size = 32_u32.saturating_sub(value.unsigned_abs().leading_zeros());
        let bits = if value < 0 { value.cast_unsigned().wrapping_sub(1) } else { value.cast_unsigned() };
        (size, bits)
    }

    /// 係数 64 個のブロックを、直流の差 `diff` で書く。区分が表に無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 表に無い区分は `None` @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
    /// - 後: 直流、交流、ブロックの終わり @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 係数はどれでも (拒む)
    fn block(&mut self, diff: i32, runs: &[i32; 64]) -> Option<()> {
        let (size, bits) = Writer::sized(diff);
        if size >= u32::from(DC_SIZES) {
            return None;
        }
        self.put(size, 5);
        self.put(bits, size);
        let mut run = 0_u32;
        for &value in runs.iter().skip(1) {
            if value == 0 {
                run = run.saturating_add(1);
                continue;
            }
            while run >= 16 {
                // (15, 0) は区分 0 の 16 番目の符号。
                self.put(15, 8);
                run = run.saturating_sub(16);
            }
            let (size, bits) = Writer::sized(value);
            if size >= u32::from(AC_SIZES) {
                return None;
            }
            self.put(size.saturating_mul(16).saturating_add(run), 8);
            self.put(bits, size);
            run = 0;
        }
        if run > 0 {
            self.put(0, 8);
        }
        Some(())
    }
}

/// 途中で切れた `data` を、Windows の読み手と同じ絵になる全体の JPEG にする。直さなくてよければ `None`。
///
/// # 契約
/// - 拒む: 終わりの印のあるファイル、足りるファイル、読まない作りは `None` @test(sake_image::file::jpeg::cut::tests::files_that_need_no_repair_are_left_alone)
/// - 後: 足りない MCU の係数を 0 にした全体の JPEG @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks) @test(sake::guests wicjpgcut::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn completed(data: &[u8]) -> Option<Vec<u8>> {
    if data.ends_with(&[0xff, 0xd9]) {
        return None;
    }
    let Scan { head, blocks, count, kept, start } = scan(data)?;
    let end = scan_end(data, start);
    let mut padded = data.get(..end)?.to_vec();
    padded.resize(end.checked_add(ZEROS)?, 0);
    let mut bits = Bits { at: u64::try_from(start).ok()?, ..Bits::default() };
    let mut writer = Writer::default();
    // 解読の直流の値と、書いた直流の値。
    let mut plain = [0_i32; 4];
    let mut written = [0_i32; 4];
    let mut short = false;
    let real = u64::try_from(end).ok()?;
    for done in 0..count {
        if head.interval != 0 && done != 0 && done.is_multiple_of(head.interval) && !short {
            plain = [0; 4];
            match bits.resume(&padded) {
                Ok(()) => {}
                // 切れた後に再開の印は無い。
                Err(Stop::More | Stop::Unmeasured | Stop::Cut) => bits = Bits { at: real, ..Bits::default() },
            }
        }
        let decoding = !short;
        for &(part, dc, ac) in &blocks {
            let mut block = [0_i32; 64];
            if decoding {
                let tables: (&Table, &Table) = (head.plain.get(dc)?, head.runs.get(ac)?);
                let mut diff = 0_i32;
                let mut sink = |k: u32, value: i32| {
                    if k == 0 {
                        diff = value;
                    } else if let Some(to) = usize::try_from(k).ok().and_then(|k| block.get_mut(k)) {
                        *to = value;
                    }
                };
                match bits.block(&padded, false, tables, &mut sink) {
                    Ok(()) => {}
                    Err(Stop::More | Stop::Unmeasured | Stop::Cut) => return None,
                }
                let sum = plain.get_mut(part)?;
                *sum = sum.wrapping_add(diff);
                block[0] = *sum;
            }
            let last = written.get_mut(part)?;
            let diff = block[0].wrapping_sub(*last);
            *last = block[0];
            writer.block(diff, &block)?;
        }
        short |= bits.at > real && bits.at.saturating_sub(real).saturating_mul(8) > u64::from(bits.left);
    }
    if !short {
        return None;
    }
    // 残りのビットは 1 で埋める。
    writer.put(0x7f, 7);
    let mut out = kept;
    out.append(&mut writer.out);
    out.extend_from_slice(&[0xff, 0xd9]);
    Some(out)
}
