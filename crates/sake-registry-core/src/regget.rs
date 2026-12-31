//! `RegGetValueA` と `RegGetValueW` の、型の絞り・大きさ・入れ物に書くものの計算。規則は guest/regget.golden。

use sake_winapi::error::WinError;

/// RRF_RT_ANY
const ANY_TYPE: u32 = 0xFFFF;
/// ERROR_DATATYPE_MISMATCH
pub const DATATYPE_MISMATCH: WinError = WinError::code::<1629>();
/// ERROR_UNSUPPORTED_TYPE
pub const UNSUPPORTED_TYPE: WinError = WinError::code::<1630>();
/// REG_BINARY
const BINARY: u32 = 3;

/// 答える文字の形の一つの単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// ANSI の 1 バイト (A 版)。
    Byte,
    /// UTF-16 の 2 バイト (W 版)。
    Word,
}

impl Unit {
    /// 単位のバイト数。
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Unit::Byte => 1,
            Unit::Word => 2,
        }
    }

    /// `count` 単位のバイト数 (32 ビットを超えれば上限に止まる)。
    ///
    /// # 契約
    /// - 後: `count` と単位の大きさの積
    #[must_use]
    pub const fn length(self, count: u32) -> u32 {
        count.saturating_mul(self.bytes())
    }

    /// 中身 `bytes` が二単位以上で、終わりの二単位が 0 か。
    ///
    /// # 契約
    /// - 後: 終わりの二単位分のバイトが全て 0 なら真
    #[must_use]
    pub fn closed(self, bytes: &[u8]) -> bool {
        let pair = match self {
            Unit::Byte => 2,
            Unit::Word => 4,
        };
        bytes.len().checked_sub(pair).and_then(|from| bytes.get(from..)).is_some_and(|tail| tail.iter().all(|byte| *byte == 0))
    }

    /// `text` の後に終わりの 0 を一単位足したバイト。
    ///
    /// # 契約
    /// - 後: `text` と一単位の 0
    #[must_use]
    pub fn terminated(self, text: &[u8]) -> Vec<u8> {
        let zero: &[u8] = match self {
            Unit::Byte => &[0],
            Unit::Word => &[0, 0],
        };
        [text, zero].concat()
    }
}

/// 値の種類 `kind` を、絞り `flags` が許すか。
///
/// # 契約
/// - 後: 絞りの種類の欄が、その種類の旗を持つ。旗の無い種類は欄の全部が立つときだけ真
#[must_use]
#[flux_rs::spec(fn(Filter, ValueKind) -> bool)]
pub const fn allows(Filter(flags): Filter, ValueKind(kind): ValueKind) -> bool {
    let types = flags & ANY_TYPE;
    let bit = match kind {
        0 => 0x01,
        1 => 0x02,
        2 => 0x04,
        3 => 0x08,
        4 => 0x10,
        7 => 0x20,
        11 => 0x40,
        _ => return types == ANY_TYPE,
    };
    types & bit != 0
}

/// 長さ `length` の REG_BINARY が、絞り `flags` の数の幅 (RRF_RT_DWORD は 4、RRF_RT_QWORD は 8) を超えるか。
///
/// # 契約
/// - 後: 絞りが 0x18 ちょうどの 4 バイトを超える REG_BINARY か、0x48 ちょうどの 8 バイトを超える REG_BINARY なら真
#[must_use]
#[flux_rs::spec(fn(Filter, ValueKind, u32) -> bool)]
pub const fn too_wide(Filter(flags): Filter, ValueKind(kind): ValueKind, length: u32) -> bool {
    let width = match flags & ANY_TYPE {
        0x18 => 4,
        0x48 => 8,
        _ => return false,
    };
    kind == BINARY && length > width
}

/// 中身を渡した答え `delivered` に、絞り `flags` を当てる。`kind` と `length` は読んだ値の種類と長さ。
///
/// # 契約
/// - 後: 許さない種類は ERROR_UNSUPPORTED_TYPE、数の幅を超える REG_BINARY は ERROR_DATATYPE_MISMATCH、他は `delivered`
#[flux_rs::spec(fn(Filter, ValueKind, u32, Result<(), WinError>) -> Result<(), WinError>)]
pub const fn filtered(flags: Filter, kind: ValueKind, length: u32, delivered: Result<(), WinError>) -> Result<(), WinError> {
    if !allows(flags, kind) {
        return Err(UNSUPPORTED_TYPE);
    }
    if too_wide(flags, kind, length) {
        return Err(DATATYPE_MISMATCH);
    }
    delivered
}

/// 値の形。読むときに足す終わりの 0 の数が違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 文字列でない値。
    Raw,
    /// REG_SZ・REG_EXPAND_SZ。0 を一つで終える。
    Text,
    /// REG_MULTI_SZ。0 を二つで終える。
    Multi,
}

/// 読み方の絞りの旗 (RRF_RT_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter(pub u32);

/// 値の種類 (REG_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueKind(pub u32);

/// 値の中身の長さ (バイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lengths {
    /// 書かれた長さ。
    pub raw: u32,
    /// 終わりに 0 が無ければ一つ足した長さ。
    pub once: u32,
}

/// 値を読むときの大きさ (答える文字の形のバイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    /// 入れ物が無いか `threshold` に足りないときに答える大きさ。
    pub small: u32,
    /// 中身を入れ物に読むのに要る大きさ。
    pub threshold: u32,
    /// 終わりの 0 を足し切った大きさ。
    pub full: u32,
}

impl Sizes {
    /// 形 `shape` の値の大きさ。`closed` は 0 が二つで終わっているか。
    ///
    /// # 契約
    /// - 後: 文字列でなければ三つとも `once`。文字列の `small` は書かれた長さに足りない 0 と形の数の 0 を足した長さ
    #[must_use]
    #[flux_rs::spec(fn(Shape, Unit, Lengths, bool) -> Sizes)]
    pub fn of(shape: Shape, unit: Unit, Lengths { raw, once }: Lengths, closed: bool) -> Sizes {
        let terminators: u32 = match shape {
            Shape::Raw => return Sizes { small: once, threshold: once, full: once },
            Shape::Text => 1,
            Shape::Multi => 2,
        };
        let written = if raw == 0 { 0 } else { once };
        let full = if shape == Shape::Multi && !closed { once.saturating_add(unit.bytes()) } else { once };
        Sizes { small: written.saturating_add(terminators.saturating_mul(unit.bytes())), threshold: if raw == 0 { full } else { once }, full }
    }
}

/// 展開した REG_EXPAND_SZ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expanded {
    /// 答える文字の形の、0 で終わる中身。
    pub bytes: Vec<u8>,
    /// 中身の長さ。
    length: u32,
    /// 展開に要る入れ物の大きさ。
    needed: u32,
}

impl Expanded {
    /// 展開した中身 `bytes`。長さが 32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 後: 展開に要る大きさは、中身の長さ (ANSI の版は ExpandEnvironmentStringsA が求める 1 文字多く)
    #[must_use]
    pub fn new(unit: Unit, bytes: Vec<u8>) -> Option<Expanded> {
        let extra = match unit {
            Unit::Byte => 1,
            Unit::Word => 0,
        };
        let length = u32::try_from(bytes.len()).ok()?;
        Some(Expanded { bytes, length, needed: length.saturating_add(extra) })
    }
}

/// 読んだ値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    /// 書かれたままの中身 (0 が無ければ一つ足してある)。
    pub bytes: Vec<u8>,
    /// A 版の文字列で、入れ物に入るなら先に書く UTF-16。
    pub under: Option<Vec<u8>>,
    /// 大きさ。
    pub sizes: Sizes,
    /// 展開して答えるなら、その中身。
    pub expanded: Option<Expanded>,
}

/// 入れ物に書くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fill {
    /// A 版の文字列で、中身より先に書く UTF-16。
    pub under: Option<Vec<u8>>,
    /// 中身 (入れ物に入るところまで書く)。
    pub stored: Vec<u8>,
    /// 中身の後に上書きするバイト (展開した文字列か、展開が入らないときの空の文字列)。
    pub over: Option<Vec<u8>>,
}

/// 入れ物への答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    /// 答える大きさ。
    pub size: u32,
    /// 成否。
    pub answer: Result<(), WinError>,
    /// 入れ物に書くもの (何も書かないなら `None`)。
    pub fill: Option<Fill>,
}

/// 読んだ値 `value` を大きさ `room` の入れ物 (無ければ `None`) に渡すときの、大きさ・成否・書くもの。
///
/// # 契約
/// - 後: 入れ物が無ければ何も書かず成功。読むのに要る大きさに足りなければ何も書かず ERROR_MORE_DATA。展開の入らない
///   入れ物には空の文字列を上書きして ERROR_MORE_DATA (guest/regget.golden)
#[must_use]
pub fn delivery(unit: Unit, value: Stored, room: Option<u32>) -> Delivery {
    let Stored { bytes: mut stored, under, sizes: Sizes { small, threshold, full }, expanded } = value;
    // 入れ物が足りないときに答える大きさ。展開するなら展開に要る大きさも入る。
    let told = match &expanded {
        Some(expanded) => full.max(expanded.needed),
        None => small,
    };
    let Some(room) = room else { return Delivery { size: told, answer: Ok(()), fill: None } };
    if room < threshold {
        return Delivery { size: told, answer: Err(WinError::MORE_DATA), fill: None };
    }
    // 入れ物に入る終わりの 0 は、中身に足して書く。
    if let Ok(full) = usize::try_from(full)
        && u32::try_from(full).is_ok_and(|full| full <= room)
    {
        stored.resize(full, 0);
    }
    let Some(Expanded { bytes, length, needed }) = expanded else {
        let answer = if full <= room { Ok(()) } else { Err(WinError::MORE_DATA) };
        return Delivery { size: full, answer, fill: Some(Fill { under, stored, over: None }) };
    };
    if room < needed {
        // 展開の入らない入れ物は、空の文字列になる。
        let empty = match unit {
            Unit::Byte => vec![0],
            Unit::Word => vec![0, 0],
        };
        return Delivery { size: full.max(needed), answer: Err(WinError::MORE_DATA), fill: Some(Fill { under, stored, over: Some(empty) }) };
    }
    let size = full.max(length);
    Delivery { size, answer: Ok(()), fill: Some(Fill { under, stored, over: Some(bytes) }) }
}

#[cfg(test)]
mod tests;
