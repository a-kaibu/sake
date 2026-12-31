//! SAFEARRAY の型・大きさ・添字の計算 (ゲストのメモリに触れない)。

use sake_save::Save;
use sake_winapi::word::Word;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// スタックに置いた記述。
const AUTO: u16 = 0x1;
/// 動かない場所に置いた記述。
pub const STATIC: u16 = 0x2;
/// 構造体の中の記述。
const EMBEDDED: u16 = 0x4;
/// 自分のものでない記述 (データも記述も放さない)。
pub const BORROWED: u16 = AUTO | STATIC | EMBEDDED;
/// 作り直せない配列。
pub const FIXED_SIZE: u16 = 0x10;
/// 記述の前に IRecordInfo がある。
pub const RECORD: u16 = 0x20;
/// 記述の前に IID がある。
pub const HAVE_IID: u16 = 0x40;
/// 記述の前に型がある。
pub const HAVE_VARTYPE: u16 = 0x80;
const BSTR: u16 = 0x100;
const UNKNOWN: u16 = 0x200;
/// 要素が IDispatch。
pub const DISPATCH: u16 = 0x400;
const VARIANT: u16 = 0x800;
/// データが記述と同じブロックにある。
pub const CREATE_VECTOR: u16 = 0x2000;
/// 写しに残る旗。
const COPIED: u16 = HAVE_VARTYPE | HAVE_IID | BSTR | UNKNOWN | DISPATCH | VARIANT;

/// VT_DISPATCH。
pub const VT_DISPATCH: u16 = 9;
/// VT_UNKNOWN。
pub const VT_UNKNOWN: u16 = 0xD;
/// VT_RECORD。
pub const VT_RECORD: u16 = 0x24;

/// 一つの次元の範囲。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Bound {
    /// 要素の数。
    pub count: u32,
    /// 一番小さい添字。
    pub low: i32,
}

impl Bound {
    /// ゲストの並び `bytes` の範囲。
    ///
    /// # 契約
    /// - 後: 数、下限の順の範囲 @kani(safearray_bounds_read_back)
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 8]) -> Self {
        let [a, b, c, d, e, f, g, h] = bytes;
        Bound { count: u32::from_le_bytes([a, b, c, d]), low: i32::from_le_bytes([e, f, g, h]) }
    }

    /// ゲストの並び。
    ///
    /// # 契約
    /// - 後: [`Bound::from_bytes`] の逆 @kani(safearray_bounds_read_back)
    #[must_use]
    pub const fn to_bytes(self) -> [u8; 8] {
        let ([a, b, c, d], [e, f, g, h]) = (self.count.to_le_bytes(), self.low.to_le_bytes());
        [a, b, c, d, e, f, g, h]
    }

    /// 上限。
    ///
    /// # 契約
    /// - 拒む: 下限と数の和から 1 を引いた値が 32 ビットに収まらなければ `None`
    /// - 後: 最後の要素の添字 (0 個なら下限の一つ前) @kani(safearray_upper_bound) @test(sake::guests sause::the_default_host_matches_windows)
    #[must_use]
    pub fn upper(self) -> Option<i32> {
        i32::try_from(i64::from(self.low).saturating_add(i64::from(self.count)).saturating_sub(1)).ok()
    }

    /// 添字 `index` の、下限からの位置。
    ///
    /// # 契約
    /// - 拒む: 範囲の外なら `None`
    /// - 後: 0 から数の前まで @kani(safearray_steps_stay_inside)
    fn step(self, index: i32) -> Option<u32> {
        let step = u32::try_from(i64::from(index).saturating_sub(i64::from(self.low))).ok()?;
        (step < self.count).then_some(step)
    }
}

/// 型 `vartype` の要素の大きさと、要素の旗。
///
/// # 契約
/// - 拒む: 配列の要素にならない型なら `None` (VT_RECORD は IRecordInfo が要る)
/// - 後: 1・2・4・8・16・24 バイトのどれか (番地と VARIANT は番地の幅) と、BSTR・IUnknown・IDispatch・VARIANT の旗 @kani(safearray_types) @test(sake::guests samake::the_default_host_matches_windows)
#[must_use]
pub const fn element(vartype: u16, word: Word) -> Option<(u32, u16)> {
    let (pointer, variant) = match word {
        Word::Narrow => (4, 16),
        Word::Wide => (8, 24),
    };
    Some(match vartype {
        0x10 | 0x11 => (1, 0),
        2 | 0xB | 0x12 => (2, 0),
        3 | 4 | 0xA | 0x13 | 0x16 | 0x17 => (4, 0),
        0x25 | 0x26 => (pointer, 0),
        5 | 6 | 7 | 0x14 | 0x15 => (8, 0),
        0xE => (16, 0),
        8 => (pointer, BSTR),
        VT_DISPATCH => (pointer, DISPATCH),
        VT_UNKNOWN => (pointer, UNKNOWN),
        0xC => (variant, VARIANT),
        _ => return None,
    })
}

/// 要素の持つ、放すもの。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Owned {
    /// BSTR。
    Text,
    /// オブジェクト。
    Object,
    /// VARIANT。
    Variant,
}

/// 旗 `features` の配列の要素の持つ、放すもの (レコードは [`RECORD`] で別に分ける)。
///
/// # 契約
/// - 拒む: 数の配列なら `None`
/// - 後: 旗のとおり @kani(safearray_owned) @test(sake::guests saown::the_default_host_matches_windows)
#[must_use]
pub const fn owned(features: u16) -> Option<Owned> {
    if features & BSTR != 0 {
        Some(Owned::Text)
    } else if features & (UNKNOWN | DISPATCH) != 0 {
        Some(Owned::Object)
    } else if features & VARIANT != 0 {
        Some(Owned::Variant)
    } else {
        None
    }
}

/// 旗 `features` の配列の写しの旗。
///
/// # 契約
/// - 後: 型・IID の旗と要素の旗だけが残り、置き場所の旗と作り直しの旗は消える @kani(safearray_owned) @test(sake::guests saown::the_default_host_matches_windows)
#[must_use]
pub const fn copied(features: u16) -> u16 {
    features & COPIED
}

/// 型 `vartype` の記述の前に置くものの旗。
///
/// # 契約
/// - 後: IDispatch と IUnknown は IID、VT_RECORD は IRecordInfo、他は型 @kani(safearray_types) @test(sake::guests samake::the_default_host_matches_windows)
#[must_use]
pub const fn hidden(vartype: u16) -> u16 {
    match vartype {
        VT_DISPATCH | VT_UNKNOWN => HAVE_IID,
        VT_RECORD => RECORD,
        _ => HAVE_VARTYPE,
    }
}

/// 旗 `features` と、記述の前の語 `stored` の表す型。
///
/// # 契約
/// - 拒む: IRecordInfo・IID・型のどの旗も無ければ `None`
/// - 後: IRecordInfo、IID (IDispatch の要素か IUnknown)、型の順に選ぶ @kani(safearray_types) @test(sake::guests sause::the_default_host_matches_windows)
#[must_use]
pub const fn vartype(features: u16, stored: u32) -> Option<u16> {
    if features & RECORD != 0 {
        Some(VT_RECORD)
    } else if features & HAVE_IID != 0 {
        Some(if features & DISPATCH != 0 { VT_DISPATCH } else { VT_UNKNOWN })
    } else if features & HAVE_VARTYPE != 0 {
        let [low, high, ..] = stored.to_le_bytes();
        Some(u16::from_le_bytes([low, high]))
    } else {
        None
    }
}

/// 大きさ `element` の要素の、範囲 `bounds` (置いてある順) の配列のバイトの数。
///
/// # 契約
/// - 拒む: 要素の大きさから順に掛けて 32 ビットを超えたら `None` (後ろに 0 個の次元が在っても)
/// - 後: 全ての数の積 @kani(safearray_sizes) @test(sake::guests samake::the_default_host_matches_windows)
#[must_use]
pub fn size(element: u32, bounds: &[Bound]) -> Option<u32> {
    let mut bytes = element;
    for bound in bounds {
        bytes = bytes.checked_mul(bound.count)?;
    }
    Some(bytes)
}

/// 添字 `indices` (左の次元から) の要素の、データの始めからの位置。`bounds` は置いてある順 (右の次元から)。
///
/// # 契約
/// - 拒む: 範囲の外の添字が在れば `None`
/// - 後: 左の次元ほど細かく進む位置に `element` を掛けたもの (32 ビットで回る) @kani(safearray_places) @test(sake::guests sause::the_default_host_matches_windows)
#[must_use]
pub fn place(element: u32, bounds: &[Bound], indices: &[i32]) -> Option<u32> {
    let mut offset = 0u32;
    let mut stride = element;
    for (bound, index) in bounds.iter().rev().zip(indices) {
        offset = offset.wrapping_add(bound.step(*index)?.wrapping_mul(stride));
        stride = stride.wrapping_mul(bound.count);
    }
    Some(offset)
}

/// 作り直しの進め方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redim {
    /// 範囲だけを書く。
    Keep,
    /// 新しいブロックへ移す。
    Move,
    /// データの無い配列に、要素が在ることになっている。
    Missing,
}

/// 配列のデータの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// 無い。
    Absent,
    /// 記述と同じブロック。
    Beside,
    /// 別のブロック。
    Apart,
}

/// 配列のデータの、前と後のバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resize {
    /// 前。
    pub old: u32,
    /// 後。
    pub new: u32,
}

/// データが `data` に在る配列を `sizes` のとおり作り直す進め方。
///
/// # 契約
/// - 後: データが無ければ、元が 0 バイトのときだけ進み、後も 0 なら範囲だけ。記述と同じブロックのデータは、増えなければそのまま。他は移す @kani(safearray_redim_plans) @test(sake::guests sause::the_default_host_matches_windows)
#[must_use]
pub const fn redim(data: Data, sizes: Resize) -> Redim {
    let Resize { old, new } = sizes;
    match data {
        Data::Absent if old != 0 => Redim::Missing,
        Data::Absent if new == 0 => Redim::Keep,
        Data::Beside if new <= old => Redim::Keep,
        Data::Absent | Data::Beside | Data::Apart => Redim::Move,
    }
}
