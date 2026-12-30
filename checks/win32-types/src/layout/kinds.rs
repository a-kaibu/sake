//! 欄の幅・大きさ・種類。

/// 番地の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// i686。
    Narrow,
    /// x86-64。
    Wide,
}

impl Width {
    /// 番地のバイト数。
    pub(super) const fn pointer(self) -> usize {
        match self {
            Self::Narrow => 4,
            Self::Wide => 8,
        }
    }

    /// 型情報の SupportedArchitecture の印。
    pub(super) const fn mark(self) -> i32 {
        match self {
            Self::Narrow => 1,
            Self::Wide => 2,
        }
    }
}

/// 大きさと境界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// バイト数。
    pub bytes: usize,
    /// 境界。
    pub align: usize,
}

/// 値の種類。幅で大きさの変わるものを分ける。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// どちらの幅でも同じバイト列。
    Same(usize),
    /// ハンドル (下の 32 ビットだけが意味を持ち、符号を広げる)。
    Handle,
    /// 同じ形の値を指す番地。
    Pointer,
    /// 幅で形の変わる値を指す番地。
    PointerTo(String),
    /// 形の決まらない所を指す番地 (void*)。
    Opaque,
    /// 関数の番地。
    Function,
    /// COM のインターフェースの番地。
    Interface,
    /// 番地の幅の符号つきの整数。
    Signed,
    /// 番地の幅の符号なしの整数。
    Unsigned,
    /// 構造体の大きさを入れる 4 バイトの欄。
    OwnSize,
    /// 重なった欄 (どの欄が入っているかは型から決まらない)。
    Union,
}

impl Kind {
    /// 表の字句。
    pub fn code(&self) -> String {
        match self {
            Self::Same(bytes) => format!("b{bytes}"),
            Self::Handle => "H".to_owned(),
            Self::Pointer => "p".to_owned(),
            Self::PointerTo(name) => format!("*{name}"),
            Self::Opaque => "v".to_owned(),
            Self::Function => "c".to_owned(),
            Self::Interface => "I".to_owned(),
            Self::Signed => "z".to_owned(),
            Self::Unsigned => "Z".to_owned(),
            Self::OwnSize => "s".to_owned(),
            Self::Union => "u".to_owned(),
        }
    }
}

/// 並びの一つの欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    /// 構造体の中の名前の道 (入れ子と配列の番号を含む)。
    pub path: String,
    /// 位置。
    pub offset: usize,
    /// 種類。
    pub kind: Kind,
}

/// 両方の幅で突き合わせた欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// 32 ビットの位置。
    pub narrow: usize,
    /// 64 ビットの位置。
    pub wide: usize,
    /// 種類。
    pub kind: Kind,
}
