//! 落とされたファイルの一覧 (CF_HDROP の DROPFILES) の読み方と、名前の書き戻し方 (Windows 実機 guest/dropfiles.golden)。
//!
//! DROPFILES は 20 バイトで、名前の並びの始まり (pFiles)、落とした位置、クライアント領域の外か (fNC)、名前が UTF-16 か
//! (fWide)。名前は 0 で終わる文字列の並びで、空の文字列で終わる。

pub mod calls;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};

/// DROPFILES のバイト数。
pub const HEADER: usize = 20;
/// 一覧の名前をすべて合わせて読む文字の数の上限。
pub const MOST_UNITS: u32 = 1 << 20;

/// 一覧の頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List {
    /// 名前の並びの番地。
    pub files: u32,
    /// 落とした位置 (POINT のバイト)。
    pub point: [u8; 8],
    /// クライアント領域の外に落としたか。
    pub nonclient: bool,
    /// 名前が UTF-16 か。
    pub wide: bool,
}

impl List {
    /// 番地 `at` の DROPFILES の中身 `bytes`。
    ///
    /// # 契約
    /// - 後: 名前の並びは `at` に pFiles を足した番地 @test(sake-shell32-core::dropfiles tests::a_written_list_reads_back)
    #[must_use]
    pub const fn new(at: u32, bytes: [u8; HEADER]) -> Self {
        let [o0, o1, o2, o3, x0, x1, x2, x3, y0, y1, y2, y3, n0, n1, n2, n3, w0, w1, w2, w3] = bytes;
        Self {
            files: at.wrapping_add(u32::from_le_bytes([o0, o1, o2, o3])),
            point: [x0, x1, x2, x3, y0, y1, y2, y3],
            nonclient: u32::from_le_bytes([n0, n1, n2, n3]) != 0,
            wide: u32::from_le_bytes([w0, w1, w2, w3]) != 0,
        }
    }
}

/// 一覧の名前か、呼び手の文字にした名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    /// ANSI のバイト。
    Ansi(Vec<u8>),
    /// UTF-16 の単位。
    Wide(Vec<u16>),
}

/// 一覧を番号でたどった結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// 番号の名前は無い。番号が 0xFFFFFFFF なら一覧の名前の数、他は 0 (guest/dropfiles.golden)。
    Without(u32),
    /// 番号の名前。
    Name(Text),
}

/// たどれない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop<E> {
    /// 読めない。
    Read(E),
    /// 一覧が [`MOST_UNITS`] より長い。
    Endless,
}

/// 番号 `index` の名前をたどる。`read` はゲストの番地から、渡した数 (1 文字の 1 か 2) のバイトを読む。
///
/// # 契約
/// - 拒む: 読めなければ [`Stop::Read`]、[`MOST_UNITS`] 文字で終わらなければ [`Stop::Endless`]
/// - 後: 番号の名前があればその名前、無ければ [`Found::Without`] @test(sake-shell32-core::dropfiles tests::a_written_list_reads_back)
pub fn find<E>(list: List, index: u32, mut read: impl FnMut(u32, usize) -> Result<Vec<u8>, E>) -> Result<Found, Stop<E>> {
    let (width, step) = if list.wide { (2, 2) } else { (1, 1) };
    let mut at = list.files;
    let mut name = Vec::new();
    let mut count: u32 = 0;
    for _ in 0..MOST_UNITS {
        let bytes = read(at, width).map_err(Stop::Read)?;
        let unit = u16::from_le_bytes([bytes.first().copied().absent(Absent::PastEnd, 0), bytes.get(1).copied().absent(Absent::PastEnd, 0)]);
        at = at.wrapping_add(step);
        if unit != 0 {
            name.push(unit);
        } else if name.is_empty() {
            return Ok(Found::Without(if index == u32::MAX { count } else { 0 }));
        } else if count == index {
            let text = if list.wide { Text::Wide(name) } else { Text::Ansi(name.iter().map(|&unit| unit.to_le_bytes()[0]).collect()) };
            return Ok(Found::Name(text));
        } else {
            count = count.saturating_add(1);
            name.clear();
        }
    }
    Err(Stop::Endless)
}

/// 呼び手の入れ物への答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// 返す値 (文字の数)。
    pub value: u32,
    /// 入れ物へ書くバイト (空なら書かない)。
    pub bytes: Vec<u8>,
    /// 入れ物に入りきらずに切ったか。
    pub cut: bool,
}

/// 呼び手の文字にした名前 `name` を、`room` 文字の入れ物へ。`buffer` は入れ物が NULL でないか。
///
/// # 契約
/// - 拒む: 長さが 32 ビットに入らなければ `None`
/// - 後: NULL の入れ物か大きさ 0 なら名前の長さを返して書かない。他は入る分の文字と終わりの 0 を書き、書いた文字の数を返す
///   @test(sake-shell32-core::dropfiles tests::a_name_is_cut_to_the_room)
#[must_use]
pub fn lay(name: &Text, room: u32, buffer: bool) -> Option<Laid> {
    let length = match name {
        Text::Ansi(bytes) => u32::try_from(bytes.len()).ok()?,
        Text::Wide(units) => u32::try_from(units.len()).ok()?,
    };
    let Some(most) = room.checked_sub(1).filter(|_| buffer) else {
        return Some(Laid { value: length, bytes: Vec::new(), cut: false });
    };
    let value = length.min(most);
    let kept = usize::try_from(value).ok()?;
    let bytes = match name {
        Text::Ansi(bytes) => bytes.iter().copied().take(kept).chain([0]).collect(),
        Text::Wide(units) => units.iter().copied().take(kept).chain([0]).flat_map(u16::to_le_bytes).collect(),
    };
    Some(Laid { value, bytes, cut: value < length })
}
