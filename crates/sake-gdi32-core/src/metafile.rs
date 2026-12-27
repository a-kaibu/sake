//! メタファイル (WMF と EMF) の記録と、そのバイト列 (guest/gdimeta.golden の Windows)。
//!
//! 記録できるのは MoveToEx と LineTo の 2 つ。メタファイルの DC へのほかの描く呼び出しは、`sake-gdi32` が断る。
//!
//! EMF の見出しの枠は、記録の外接の四角を装置の画素から 0.01 mm へ直したもの (四捨五入、半分は 0 から遠い方)。線の無い記録の四角は
//! (0, 0, -1, -1)。CreateEnhMetaFile に枠を渡せば、枠はそれ。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 見出しの固定の部分 (説明を除く) の大きさ。
const HEADER: usize = 108;
/// EMR_MOVETOEX・EMR_LINETO。
const EMR_MOVE: u32 = 27;
const EMR_LINE: u32 = 54;
/// EMR_EOF。
const EMR_EOF: u32 = 14;
/// ENHMETA_SIGNATURE (" EMF")。
const SIGNATURE: u32 = 0x464D_4520;
/// WMF の META_MOVETO・META_LINETO。
const META_MOVE: u16 = 0x0214;
const META_LINE: u16 = 0x0213;

/// メタファイルを作った装置の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Device {
    /// 画素の数 (HORZRES・VERTRES)。
    #[save(1)]
    pub pixels: Size<i32>,
    /// mm の長さ (HORZSIZE・VERTSIZE)。
    #[save(2)]
    pub millimeters: Size<i32>,
    /// µm の長さ。
    #[save(3)]
    pub micrometers: Size<i32>,
}

/// 測った画面 (CI の Windows、1024x768 画素、96 DPI)。
pub const MEASURED: Device = Device { pixels: Size { width: 1024, height: 768 }, millimeters: Size { width: 271, height: 203 }, micrometers: Size { width: 270_933, height: 203_200 } };

/// 記録した 1 つの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Record {
    /// MoveToEx。
    #[save(1)]
    MoveTo(#[save(1)] Point<i32>),
    /// LineTo。
    #[save(2)]
    LineTo(#[save(1)] Point<i32>),
}

/// EMF の見出しの、作ったときに決まる部分。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Heading {
    /// CreateEnhMetaFile に渡した枠 (0.01 mm)。
    #[save(1)]
    pub frame: Option<Rect<i32>>,
    /// 説明 (終わりの 2 つの NUL を含む UTF-16)。渡さなければ空。
    #[save(2)]
    pub description: Vec<u16>,
    /// 参照の装置の大きさ。
    #[save(3)]
    pub device: Device,
}

/// メタファイルの DC に記録した中身。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Drawing {
    /// 呼び出しの順の記録。
    #[save(1)]
    records: Vec<Record>,
}

/// 線の無い記録の外接の四角。
const EMPTY: Rect<i32> = Rect { left: 0, top: 0, right: -1, bottom: -1 };

impl Drawing {
    /// ペンの位置 (始めは (0, 0))。
    ///
    /// # 契約
    /// - 後: 最後の記録の点 @test(the_position_follows_the_last_record)
    #[must_use]
    pub fn position(&self) -> Point<i32> {
        match self.records.last() {
            Some(Record::MoveTo(point) | Record::LineTo(point)) => *point,
            None => Point { x: 0, y: 0 },
        }
    }

    /// MoveToEx を記録して、前の位置を返す。
    ///
    /// # 契約
    /// - 後: 位置は `to` で、返すのは前の位置 @test(the_position_follows_the_last_record)
    pub fn move_to(&mut self, to: Point<i32>) -> Point<i32> {
        let old = self.position();
        self.records.push(Record::MoveTo(to));
        old
    }

    /// LineTo を記録する。
    ///
    /// # 契約
    /// - 後: 位置は `to` @test(the_position_follows_the_last_record)
    pub fn line_to(&mut self, to: Point<i32>) {
        self.records.push(Record::LineTo(to));
    }

    /// 線の端の外接の四角 (端の点を含む)。
    ///
    /// # 契約
    /// - 後: すべての線の始めと終わりの点を含む最も小さい四角。線が無ければ (0, 0, -1, -1) @test(the_bounds_hold_every_line)
    #[must_use]
    pub fn bounds(&self) -> Rect<i32> {
        let mut bounds: Option<Rect<i32>> = None;
        let mut at = Point { x: 0, y: 0 };
        for record in &self.records {
            match *record {
                Record::MoveTo(to) => at = to,
                Record::LineTo(to) => {
                    for point in [at, to] {
                        let alone = Rect { left: point.x, top: point.y, right: point.x, bottom: point.y };
                        bounds = Some(match bounds {
                            Some(held) => Rect { left: held.left.min(point.x), top: held.top.min(point.y), right: held.right.max(point.x), bottom: held.bottom.max(point.y) },
                            None => alone,
                        });
                    }
                    at = to;
                }
            }
        }
        bounds.absent(Absent::Empty, EMPTY)
    }

    /// WMF のバイト列。座標は下の 16 ビットだけを残す。
    ///
    /// # 契約
    /// - 後: 見出し 9 語、記録ごとに 5 語、終わりの 3 語 @test(windows_bytes_say_their_own_size)
    #[must_use]
    pub fn windows_bytes(&self) -> Vec<u8> {
        let words = self.records.len().saturating_mul(5).saturating_add(12);
        let largest: u32 = if self.records.is_empty() { 3 } else { 5 };
        let mut out = Vec::new();
        for word in [1u16, 9, 0x300] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(&u32::clamped(words).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&largest.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for record in &self.records {
            let (function, point) = match *record {
                Record::MoveTo(point) => (META_MOVE, point),
                Record::LineTo(point) => (META_LINE, point),
            };
            out.extend_from_slice(&5u32.to_le_bytes());
            out.extend_from_slice(&function.to_le_bytes());
            for coordinate in [point.y, point.x] {
                let [low, high, ..] = coordinate.to_le_bytes();
                out.extend_from_slice(&[low, high]);
            }
        }
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    /// EMF のバイト列。
    ///
    /// # 契約
    /// - 後: 見出し (説明は 4 バイトの境まで)、記録ごとに 16 バイト、終わりの 20 バイト。見出しの大きさと数はその中身 @test(enhanced_bytes_say_their_own_size)。枠は `heading.frame` か、無ければ外接の四角を直したもの @test(the_frame_is_given_or_taken_from_the_bounds)
    #[must_use]
    pub fn enhanced_bytes(&self, heading: &Heading) -> Vec<u8> {
        let header = HEADER.saturating_add(heading.description.len().saturating_mul(2).next_multiple_of(4));
        let total = header.saturating_add(self.records.len().saturating_mul(16)).saturating_add(20);
        let bounds = self.bounds();
        let frame = heading.frame.absent(Absent::Omitted, frame_of(bounds, heading.device));
        let described = !heading.description.is_empty();
        let device = heading.device;
        let mut out = Vec::new();
        let mut word = |value: u32| out.extend_from_slice(&value.to_le_bytes());
        word(1);
        word(u32::clamped(header));
        for side in [bounds.left, bounds.top, bounds.right, bounds.bottom, frame.left, frame.top, frame.right, frame.bottom] {
            word(side.cast_unsigned());
        }
        word(SIGNATURE);
        word(0x1_0000);
        word(u32::clamped(total));
        word(u32::clamped(self.records.len().saturating_add(2)));
        word(1);
        word(u32::clamped(heading.description.len()));
        word(if described { u32::clamped(HEADER) } else { 0 });
        word(0);
        for side in [device.pixels.width, device.pixels.height, device.millimeters.width, device.millimeters.height] {
            word(side.cast_unsigned());
        }
        for _ in 0..3 {
            word(0);
        }
        word(device.micrometers.width.cast_unsigned());
        word(device.micrometers.height.cast_unsigned());
        for unit in &heading.description {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.resize(header, 0);
        let mut word = |value: u32| out.extend_from_slice(&value.to_le_bytes());
        for record in &self.records {
            let (kind, point) = match *record {
                Record::MoveTo(point) => (EMR_MOVE, point),
                Record::LineTo(point) => (EMR_LINE, point),
            };
            word(kind);
            word(16);
            word(point.x.cast_unsigned());
            word(point.y.cast_unsigned());
        }
        for value in [EMR_EOF, 20, 0, 16, 20] {
            word(value);
        }
        out
    }
}

/// 画素の位置 `at` の、長さ `millimeters` を `pixels` 画素で割る装置での 0.01 mm の位置 (四捨五入、半分は 0 から遠い方)。
fn hundredths(at: i32, (millimeters, pixels): (i32, i32)) -> i32 {
    let scaled = i128::from(at).saturating_mul(i128::from(millimeters)).saturating_mul(100);
    let pixels = i128::from(pixels).max(1);
    let half = pixels.checked_div(2).absent(Absent::DividedByZero, 0);
    let rounded = if scaled < 0 { scaled.saturating_sub(half) } else { scaled.saturating_add(half) };
    let quotient = rounded.checked_div(pixels).absent(Absent::DividedByZero, 0);
    i32::clamped(quotient)
}

/// 外接の四角 `bounds` (画素) の枠 (0.01 mm)。
///
/// # 契約
/// - 後: 4 辺を装置の mm と画素の比で直す @test(the_frame_is_given_or_taken_from_the_bounds)
#[must_use]
pub fn frame_of(bounds: Rect<i32>, device: Device) -> Rect<i32> {
    let across = (device.millimeters.width, device.pixels.width);
    let down = (device.millimeters.height, device.pixels.height);
    Rect { left: hundredths(bounds.left, across), top: hundredths(bounds.top, down), right: hundredths(bounds.right, across), bottom: hundredths(bounds.bottom, down) }
}

/// CreateEnhMetaFile が枠 `frame` を受け付けるか。
///
/// # 契約
/// - 後: 右が左より小さいか下が上より小さければ偽 (幅や高さが 0 の枠は受け付ける) @test(a_backwards_frame_is_refused)
#[must_use]
pub const fn accepts(frame: Rect<i32>) -> bool {
    frame.right >= frame.left && frame.bottom >= frame.top
}

/// 説明の長さ: 初めて NUL が 2 つ続く所までの数。
///
/// # 契約
/// - 拒む: NUL が 2 つ続かなければ `None`
/// - 後: 続く 2 つの NUL を含む数 @test(a_description_ends_at_the_first_two_nuls)
#[must_use]
pub fn description_length(units: &[u16]) -> Option<usize> {
    units.windows(2).position(|pair| pair == [0, 0]).map(|at| at.saturating_add(2))
}

/// GetEnhMetaFileHeader が大きさ `size` の入れ物へ写す見出し。`bytes` は EMF のバイト列。
///
/// # 契約
/// - 拒む: 88 より小さい入れ物か、108 バイトに満たないバイト列は `None`
/// - 後: 88・100・108 のうち `size` 以下で最も大きい長さを写し、見出しの大きさの欄をその長さにする @test(a_header_is_cut_to_the_versions)
#[must_use]
pub fn header_copy(bytes: &[u8], size: u32) -> Option<Vec<u8>> {
    let length: u32 = match size {
        0..88 => return None,
        88..100 => 88,
        100..108 => 100,
        108.. => 108,
    };
    let mut header = bytes.get(..sake_num::host_len(length))?.to_vec();
    header.get_mut(4..8)?.copy_from_slice(&length.to_le_bytes());
    Some(header)
}

/// 見出しの大きさ (説明を含む)。GetEnhMetaFileHeader に NULL を渡したときの答え。
///
/// # 契約
/// - 拒む: 8 バイトに満たなければ `None`
/// - 後: 見出しの記録の大きさの欄 @test(enhanced_bytes_say_their_own_size)
#[must_use]
pub fn header_size(bytes: &[u8]) -> Option<u32> {
    bytes.get(4..8).and_then(|part| part.try_into().ok()).map(u32::from_le_bytes)
}

/// メタファイルの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Format {
    /// WMF (Windows のメタファイル)。
    #[save(1)]
    Windows,
    /// EMF (拡張メタファイル)。
    #[save(2)]
    Enhanced,
}
