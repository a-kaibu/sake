//! ImageGetDigestStream: 像のうち署名の対象になるバイトを、呼ぶ順に並べる。
//!
//! 全て Windows 実機 (guest/imagedigest.golden から imagedigest6.golden) で測った。順は、DOS の見出し、NT の見出し、節の表、
//! 節ごとの中身。見出しは写しで、署名で変わる欄と、外す節が動かす欄を 0 にする。中身は、デバッグの節・資源の表・取り込みの
//! 束縛で書き換わる欄を、指定 (level) に応じて抜く。

pub mod calls;
mod headers;
mod imports;
mod strip;

#[cfg(test)]
mod tests;

use headers::{Headers, at};
use strip::Strip;

/// Windows が受けない像、または測っていない像。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// imagehlp が受けない像 (ERROR_INVALID_PARAMETER で何も呼ばない)。
    Image,
    /// 節の中身の位置が 32 ビットを超えて回り込む像。
    Wraps,
    /// 節の表がオプションの見出しのデータディレクトリより前の欄に重なる像。
    Overlapped,
}

/// 呼ぶバイト列と、その後の答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// 呼ぶ順のバイト列。
    pub chunks: Vec<Vec<u8>>,
    /// 最後まで並べられたか。偽なら、呼び終えた後で ERROR_INVALID_PARAMETER。
    pub complete: bool,
}

/// 指定の中の、含める物。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Level(u32);

impl Level {
    /// デバッグの節を含める (CERT_PE_IMAGE_DIGEST_DEBUG_INFO)。
    const fn debug(self) -> bool {
        self.0 & 1 != 0
    }

    /// 資源の表を含める (CERT_PE_IMAGE_DIGEST_RESOURCES)。
    const fn resources(self) -> bool {
        self.0 & 2 != 0
    }

    /// 取り込みの束縛の欄を含める (CERT_PE_IMAGE_DIGEST_ALL_IMPORT_INFO)。
    const fn imports(self) -> bool {
        self.0 & 4 != 0
    }
}

/// 抜く範囲 (ファイルの中の位置)。空の範囲は、中身をそこで二つに分ける。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cut {
    /// 始め。
    pub start: u64,
    /// 終わり (含まない)。始め以上。
    pub end: u64,
}

impl Cut {
    /// 位置 `start` から `size` バイト。32 ビットで回り込む大きさは空の範囲。
    fn wrapping(start: u32, size: u32) -> Self {
        let end = start.wrapping_add(size).max(start);
        Self { start: u64::from(start), end: u64::from(end) }
    }
}

/// `span` から `cuts` を抜いた残り。`cuts` は始め・終わりの順に並んでいること。
///
/// # 契約
/// - 後: 残りは `span` の中のどの抜く範囲にも無いバイトの全てで、順に並び、空のものは無い @test(pieces_are_the_bytes_outside_the_cuts)
#[must_use]
pub fn pieces(span: Cut, cuts: &[Cut]) -> Vec<Cut> {
    let mut out = Vec::new();
    let mut from = span.start;
    for cut in cuts {
        if cut.start >= span.end {
            break;
        }
        if cut.start > from {
            out.push(Cut { start: from, end: cut.start });
        }
        from = from.max(cut.end);
    }
    if from < span.end {
        out.push(Cut { start: from, end: span.end });
    }
    out
}

/// ファイル `file` の `range` のバイト。ファイルの終わりより後ろは 0 (写像の頁の残り)。
fn bytes(file: &[u8], range: Cut) -> Vec<u8> {
    (range.start..range.end).map(|place| at(file, place)).collect()
}

/// ファイル全体 `file` の像を、指定 `level` で呼ぶバイト列。
///
/// # Errors
///
/// imagehlp の受けない像と、節の位置が回り込む像。
///
/// # 契約
/// - 後: 検査和と証明書のディレクトリの欄は 0 で、証明書の表とファイルの後ろの余りは呼ばない。3 ビットより上の指定は見ない @test(headers_hide_the_signature_fields)
pub fn plan(file: &[u8], level: u32) -> Result<Plan, Refused> {
    let level = Level(level);
    let image = Headers::open(file).ok_or(Refused::Image)?;
    if image.overlapped() {
        return Err(Refused::Overlapped);
    }
    let strip = Strip::of(&image, level);
    let mut chunks = vec![bytes(file, Cut { start: 0, end: u64::from(image.lfanew) }), strip.nt(&image), strip.table(&image)];
    let mut cuts = Vec::new();
    if !level.imports() {
        let Some(found) = imports::cuts(&image) else { return Ok(Plan { chunks, complete: false }) };
        cuts = found;
    }
    if !level.resources()
        && let Some(start) = image.mapped(image.directory(headers::RESOURCE).rva)
    {
        cuts.push(Cut::wrapping(start, image.directory(headers::RESOURCE).size));
    }
    cuts.sort_unstable();
    for section in &image.sections {
        if section.raw_size == 0 || strip.drops(&image, section) {
            continue;
        }
        let end = section.raw.checked_add(section.raw_size).ok_or(Refused::Wraps)?;
        if u64::from(end) > image.bound() {
            return Ok(Plan { chunks, complete: false });
        }
        let span = Cut { start: u64::from(section.raw), end: u64::from(end) };
        chunks.extend(pieces(span, &cuts).into_iter().map(|piece| bytes(file, piece)));
    }
    Ok(Plan { chunks, complete: true })
}
