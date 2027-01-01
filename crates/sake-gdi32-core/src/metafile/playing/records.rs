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

/// 2 バイトずつの語。
fn words(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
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

/// 読めたレコード。
enum Read {
    /// 再生で何もしない。
    Comment,
    /// 再生する。
    Played(Step),
}

/// レコードを読む。読めなければ `None`。
fn step(function: u16, args: &[u16]) -> Option<Read> {
    Some(Read::Played(match (function, args) {
        (0x0626, _) => return Some(Read::Comment),
        (0x02FA, &[style, width, _, low, high]) => Step::Create(Made::Pen(PenRecord { style, width: width.cast_signed(), color: long(low, high) })),
        (0x02FC, &[style, low, high, hatch]) => Step::Create(Made::Brush(BrushRecord { style, color: long(low, high), hatch })),
        (0x012D, &[index]) => Step::Select(index),
        (0x01F0, &[index]) => Step::Delete(index),
        _ => Step::Apply(command(function, args)?),
    }))
}

/// WMF のバイト列を読む。見出しの形 (種類 1 か 2、見出し 9 語)、各レコードの長さ、終わりのレコードがそろわなければ `None`。
///
/// # 契約
/// - 後: どんなバイト列でも止まらずに答える @test(crate::metafile::playing::records::tests::any_bytes_are_read_or_refused)
#[must_use]
pub fn read(bytes: &[u8]) -> Option<Program> {
    let (header, mut rest) = bytes.split_at_checked(HEADER)?;
    let header = words(header);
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
        let args = words(record.get(6..)?);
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
