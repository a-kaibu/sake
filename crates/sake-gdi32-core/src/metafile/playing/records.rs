//! WMF のレコードの読み方。番号と引数の順は [MS-WMF] (座標は y が先)。
//!
//! 知らない番号と、長さが番号の形に合わないレコードは読まない。読めないレコードのあるメタファイルは再生しない。

use sake_geom::{Point, Rect};

#[cfg(test)]
mod tests;

/// 見出しの大きさ (バイト)。
const HEADER: usize = 18;

/// `CreatePenIndirect` のレコードの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PenRecord {
    /// 線の形。
    pub style: u16,
    /// 太さ。
    pub width: i16,
    /// COLORREF。
    pub color: u32,
}

/// `CreateBrushIndirect` のレコードの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrushRecord {
    /// ブラシの形。
    pub style: u16,
    /// COLORREF。
    pub color: u32,
    /// ハッチの番号。
    pub hatch: u16,
}

/// 値を 1 つ置くレコードの対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `SetMapMode`。
    MapMode,
    /// `SetBkMode`。
    BkMode,
    /// `SetROP2`。
    Rop2,
    /// `SetStretchBltMode`。
    StretchMode,
    /// `SetPolyFillMode`。
    PolyFill,
}

/// 色を置くレコードの対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// `SetBkColor`。
    Background,
    /// `SetTextColor`。
    Text,
}

/// DC の状態を変えるか描くレコード。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// `SaveDC`。
    Save,
    /// `RestoreDC`。
    Restore(i16),
    /// `SetWindowOrgEx`。
    WindowOrigin(Point<i16>),
    /// `SetWindowExtEx`。
    WindowExtent(Point<i16>),
    /// 値を置く。
    Set(Setting, u16),
    /// 色を置く。
    Color(Ink, u32),
    /// `Polyline`。
    Polyline(Vec<Point<i16>>),
    /// `Polygon`。
    Polygon(Vec<Point<i16>>),
    /// `Ellipse`。
    Ellipse(Rect<i16>),
    /// `Rectangle`。
    Rectangle(Rect<i16>),
    /// `MoveToEx`。
    MoveTo(Point<i16>),
    /// `LineTo`。
    LineTo(Point<i16>),
}

/// 作るオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// ペン。
    Pen(PenRecord),
    /// ブラシ。
    Brush(BrushRecord),
}

/// 再生するレコード。印刷の注釈 (`Escape`) は再生で何もしないので、読むときに捨てる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// DC の状態を変えるか描く。
    Apply(Command),
    /// オブジェクトを作って、表の空いた番号に入れる。
    Create(Made),
    /// 表の番号のオブジェクトを選ぶ。
    Select(u16),
    /// 表の番号のオブジェクトを消す。
    Delete(u16),
}

/// 読んだメタファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// オブジェクトの表の大きさ。
    pub objects: u16,
    /// 終わりのレコードまでの順のレコード。
    pub steps: Vec<Step>,
}

/// 下の語と上の語からの 32 ビット。
const fn long(low: u16, high: u16) -> u32 {
    let [a, b] = low.to_le_bytes();
    let [c, d] = high.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// (y, x) の順の語の組を点にする。
const fn point(y: u16, x: u16) -> Point<i16> {
    Point { x: x.cast_signed(), y: y.cast_signed() }
}

/// 点の数と、(x, y) の順の座標の組。
fn points(args: &[u16]) -> Option<Vec<Point<i16>>> {
    let (&count, coordinates) = args.split_first()?;
    let (pairs, rest) = coordinates.as_chunks::<2>();
    (rest.is_empty() && pairs.len() == usize::from(count)).then(|| pairs.iter().map(|&[x, y]| Point { x: x.cast_signed(), y: y.cast_signed() }).collect())
}

/// (下, 右, 上, 左) の順の矩形。
const fn rect([bottom, right, top, left]: [u16; 4]) -> Rect<i16> {
    Rect { left: left.cast_signed(), top: top.cast_signed(), right: right.cast_signed(), bottom: bottom.cast_signed() }
}

/// 番号 `function` と引数の語 `args` のレコード。
fn command(function: u16, args: &[u16]) -> Option<Command> {
    let setting = |which| match args {
        &[value] | &[value, _] => Some(Command::Set(which, value)),
        _ => None,
    };
    let color = |which| match args {
        &[low, high] => Some(Command::Color(which, long(low, high))),
        _ => None,
    };
    match (function, args) {
        (0x001E, []) => Some(Command::Save),
        (0x0127, &[level]) => Some(Command::Restore(level.cast_signed())),
        (0x020B, &[y, x]) => Some(Command::WindowOrigin(point(y, x))),
        (0x020C, &[y, x]) => Some(Command::WindowExtent(point(y, x))),
        (0x0103, _) => setting(Setting::MapMode),
        (0x0102, _) => setting(Setting::BkMode),
        (0x0104, _) => setting(Setting::Rop2),
        (0x0107, _) => setting(Setting::StretchMode),
        (0x0106, _) => setting(Setting::PolyFill),
        (0x0201, _) => color(Ink::Background),
        (0x0209, _) => color(Ink::Text),
        (0x0325, _) => points(args).map(Command::Polyline),
        (0x0324, _) => points(args).map(Command::Polygon),
        (0x0418, &[b, r, t, l]) => Some(Command::Ellipse(rect([b, r, t, l]))),
        (0x041B, &[b, r, t, l]) => Some(Command::Rectangle(rect([b, r, t, l]))),
        (0x0214, &[y, x]) => Some(Command::MoveTo(point(y, x))),
        (0x0213, &[y, x]) => Some(Command::LineTo(point(y, x))),
        _ => None,
    }
}

/// [MS-WMF] が定める番号のうち、再生を書いていないもの。読まずに再生すると描く物が欠けるので、断る。
const DEFINED: [u16; 47] = [
    0x0035, 0x0037, 0x00F7, 0x0105, 0x0108, 0x012A, 0x012B, 0x012C, 0x012E, 0x0139, 0x0142, 0x0149, 0x01F9, 0x020A, 0x020D, 0x020E, 0x020F, 0x0211, 0x0220, 0x0228, 0x0231, 0x0234, 0x02FB,
    0x0410, 0x0412, 0x0415, 0x0416, 0x0419, 0x041F, 0x0429, 0x0436, 0x0521, 0x0538, 0x0548, 0x061C, 0x061D, 0x06FF, 0x0817, 0x081A, 0x0830, 0x0922, 0x0940, 0x0A32, 0x0B23, 0x0B41, 0x0D33, 0x0F43,
];

/// 読めたレコード。
enum Read {
    /// 再生で何もしない。
    Comment,
    /// 再生する。
    Played(Step),
}

/// [MS-WMF] が定める番号か。
fn known(function: u16) -> bool {
    const PLAYED: [u16; 22] = [
        0x001E, 0x0127, 0x020B, 0x020C, 0x0103, 0x0102, 0x0104, 0x0107, 0x0106, 0x0201, 0x0209, 0x02FA, 0x02FC, 0x012D, 0x01F0, 0x0325, 0x0324, 0x0418, 0x041B, 0x0214, 0x0213, 0x0626,
    ];
    PLAYED.contains(&function) || DEFINED.contains(&function)
}

/// レコードを読む。読めなければ `None`。
fn step(function: u16, args: &[u16]) -> Option<Read> {
    Some(Read::Played(match (function, args) {
        // 印刷の注釈、定めの無い番号、色の語が足りない SetBkColor は何もしない (guest/playstate.golden の unknown と
        // color.short)。
        (function, args) if !known(function) || function == 0x0626 || (function == 0x0201 && args.len() == 1) => return Some(Read::Comment),
        (0x02FA, &[style, width, _, low, high]) => Step::Create(Made::Pen(PenRecord { style, width: width.cast_signed(), color: long(low, high) })),
        (0x02FC, &[style, low, high, hatch]) => Step::Create(Made::Brush(BrushRecord { style, color: long(low, high), hatch })),
        (0x012D, &[index]) => Step::Select(index),
        (0x01F0, &[index]) => Step::Delete(index),
        _ => Step::Apply(command(function, args)?),
    }))
}

/// 最初のレコードの長さが壊れているか。そういう WMF の再生は、何もせずに FALSE (guest/playstate.golden の past と record.two)。
///
/// # 契約
/// - 後: 見出しより短い物は偽 @test(crate::metafile::playing::records::tests::a_first_record_past_the_end_is_broken)
#[must_use]
pub fn starts_broken(bytes: &[u8]) -> bool {
    let Some(rest) = bytes.get(HEADER..) else { return false };
    let Some(&[a, b, c, d]) = rest.first_chunk::<4>() else { return false };
    let length = usize::try_from(u32::from_le_bytes([a, b, c, d])).ok().filter(|&words| words >= 3).and_then(|words| words.checked_mul(2));
    length.is_none_or(|length| length > rest.len())
}

/// WMF のバイト列を読む。見出しの形 (種類 1 か 2、見出し 9 語)、各レコードの長さ、終わりのレコードがそろわなければ `None`。
///
/// # 契約
/// - 後: どんなバイト列でも止まらずに答える @test(crate::metafile::playing::records::tests::any_bytes_are_read_or_refused)
#[must_use]
pub fn read(bytes: &[u8]) -> Option<Program> {
    let (header, mut rest) = bytes.split_at_checked(HEADER)?;
    let (pairs, _) = header.as_chunks::<2>();
    let header: Vec<u16> = pairs.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
    let (&kind, &size, &objects) = (header.first()?, header.get(1)?, header.get(5)?);
    if !matches!(kind, 1 | 2) || size != 9 {
        return None;
    }
    let mut steps = Vec::new();
    loop {
        let (&[a, b, c, d, e, f], _) = rest.split_first_chunk::<6>()?;
        let length = usize::try_from(u32::from_le_bytes([a, b, c, d])).ok()?.checked_mul(2)?;
        let function = u16::from_le_bytes([e, f]);
        let (record, tail) = rest.split_at_checked(length)?;
        let (pairs, _) = record.get(6..)?.as_chunks::<2>();
        let args: Vec<u16> = pairs.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
        if function == 0 {
            return Some(Program { objects, steps });
        }
        match step(function, &args)? {
            Read::Comment => {}
            Read::Played(step) => steps.push(step),
        }
        rest = tail;
    }
}
