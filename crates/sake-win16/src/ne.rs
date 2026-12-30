//! NE 形式 (16 ビットの Windows の実行ファイルと DLL) の解析: ファイルのバイト列から、配置前のイメージを作る。
//!
//! 形は Microsoft の「Executable-File Header Format」に従う。解析はファイルの中の番号と位置を全て確かめ、
//! 読めた [`Image`] の中では、セグメントの番号は必ずあるセグメントを、再配置の場所は必ずそのセグメントの中を指す。
//! 壊れたファイル ([`NeError::Truncated`]・[`NeError::Malformed`]) と、正しいがこのローダの対応範囲に無いファイル
//! ([`NeError::Unsupported`]) を区別する。

mod entries;
mod names;
mod read;
mod relocations;
mod resources;

pub use self::entries::{Entries, Entry, Place};
pub use self::names::{Name, Names};
pub use self::read::parse;
use self::read::sector_at;
pub use self::relocations::{Coprocessor, Relocation, Source, Target};
pub use self::resources::{Id, Resource};

/// セグメントの数の上限。番号は 1 バイトで書かれ、0 は「無し」、0xFE は定数、0xFF は動かせる入口の印である。
pub const MAX_SEGMENTS: u16 = 0xFD;

/// ファイルが途中で終わっていた場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// DOS ヘッダ。
    DosHeader,
    /// NE のヘッダ。
    Header,
    /// セグメントの表。
    SegmentTable,
    /// セグメントの内容。
    SegmentData,
    /// セグメントの再配置の表。
    Relocations,
    /// 入口の表。
    EntryTable,
    /// 参照するモジュールの表と、その名前。
    Modules,
    /// 残る名前の表 (resident) と残らない名前の表 (nonresident)。
    Names,
    /// 資源の表。
    Resources,
}

/// ファイルの壊れ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defect {
    /// 先頭が `MZ` でない。
    DosMagic,
    /// `NE` が無い。
    NeMagic,
    /// セグメントの数が [`MAX_SEGMENTS`] を越える。
    SegmentCount,
    /// ファイルの中の内容が、割り当てる大きさより長い。
    SegmentSize,
    /// 無いセグメントを指す。
    SegmentNumber,
    /// 自動データのセグメントがデータでない、または要るのに番号が無い。
    AutoData,
    /// 再配置の場所がセグメントの外にある、または別の再配置の場所と重なる。
    RelocationSite,
    /// 再配置の書き方の番号が仕様に無い。
    RelocationSource,
    /// 再配置の相手が無い (モジュール・入口・浮動小数点の種類の番号)。
    RelocationTarget,
    /// モジュールの名前が無い、または import の名前が空。
    Name,
    /// 資源の位置がファイルの外にある。
    Resource,
}

/// 正しいファイルだが、このローダが扱わないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// Windows 以外の OS のファイル。値はヘッダの対象の OS (1 は OS/2)。
    System(u8),
    /// 自分のセグメントを自分で読み込むファイル (先頭のセグメントに読み込みのコードを持つ)。
    SelfLoading,
    /// リンカが誤りを見つけたまま作ったファイル (Windows は読み込まない)。
    LinkErrors,
    /// 繰り返しの形で縮めたセグメント。
    Iterated,
}

/// 解析の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeError {
    /// ファイルが途中で終わっている。
    Truncated(Part),
    /// ファイルが壊れている。
    Malformed(Defect),
    /// 対応範囲に無い。
    Unsupported(Feature),
}

/// イメージの中にあることを確かめたセグメントの番号 (1 から)。解析だけが作る。
///
/// ```compile_fail,E0423
/// let made = sake_win16::ne::SegmentNumber(1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SegmentNumber(u8);

impl SegmentNumber {
    /// `number` が `count` 個のセグメントの一つか。
    ///
    /// # 契約
    /// - 拒む: 0 か、`count` か [`MAX_SEGMENTS`] より大きければ `Malformed(SegmentNumber)`
    /// - 後: 1 から `count` までの番号 @kani(segment_numbers_are_inside_the_table)
    pub(crate) fn new(number: u16, count: u16) -> Result<SegmentNumber, NeError> {
        let bad = NeError::Malformed(Defect::SegmentNumber);
        if number == 0 || number > count || number > MAX_SEGMENTS {
            return Err(bad);
        }
        match u8::try_from(number) {
            Ok(number) => Ok(SegmentNumber(number)),
            Err(_) => Err(bad),
        }
    }

    /// ファイルに書かれた番号 (1 から)。
    ///
    /// # 契約
    /// - 後: 1 からの番号 @kani(segment_numbers_are_inside_the_table)
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// セグメントの並びの中の位置 (0 から)。
    ///
    /// # 契約
    /// - 後: 番号より一つ小さい位置 @kani(segment_numbers_are_inside_the_table)
    #[must_use]
    pub fn index(self) -> usize {
        usize::from(self.0).saturating_sub(1)
    }
}

/// セグメントの中の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Far {
    /// セグメント。
    pub segment: SegmentNumber,
    /// セグメントの中の位置。
    pub offset: u16,
}

/// セグメントの中身の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// コード。`execute_only` なら読めない。
    Code {
        /// 実行だけできるか。
        execute_only: bool,
    },
    /// データ。`read_only` なら書けない。
    Data {
        /// 読むことだけできるか。
        read_only: bool,
    },
}

/// 一つのセグメント。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 種類。
    pub kind: Kind,
    /// 動かしてよいか (`MOVEABLE`)。
    pub moveable: bool,
    /// 使う前に読み込むか (`PRELOAD`)。
    pub preload: bool,
    /// 捨てて読み直してよいか (捨てる順の値が 0 でない)。
    pub discardable: bool,
    /// 割り当てる大きさだけの内容。ファイルに無い後ろは 0 で、再配置の鎖はファイルのまま残っている。
    pub contents: Vec<u8>,
    /// 再配置 (ファイルの順)。
    pub relocations: Vec<Relocation>,
}

/// 自動データのセグメント (DGROUP) の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoData {
    /// 無い (`NOAUTODATA`)。
    None,
    /// 全ての実体が一つを分け合う (`SINGLEDATA`、DLL)。
    Single(SegmentNumber),
    /// 実体ごとに一つ持つ (`MULTIPLEDATA`、アプリ)。
    Multiple(SegmentNumber),
}

/// 最初のスタックの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    /// ヘッダに無い (SS:SP が 0:0)。DLL は呼んだタスクのスタックを使う。
    None,
    /// 自動データのセグメントの、静的なデータの後ろに置くスタックの終わり (SP が 0)。
    AfterData,
    /// ヘッダに書かれた位置。
    At(Far),
}

/// 期待する Windows の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    /// 大きい版 (3.10 の 3)。
    pub major: u8,
    /// 小さい版 (3.10 の 10)。
    pub minor: u8,
}

/// 配置前のイメージ。内容を持つので複製しない。
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    /// DLL か。
    pub library: bool,
    /// セグメント (番号の順)。
    pub segments: Vec<Segment>,
    /// 自動データのセグメント。
    pub auto_data: AutoData,
    /// 局所ヒープの初めの大きさ。
    pub heap: u16,
    /// スタックの大きさ。
    pub stack_size: u16,
    /// 最初に実行する場所。無い (CS:IP が 0:0) DLL もある。
    pub start: Option<Far>,
    /// 最初のスタック。
    pub stack: Stack,
    /// 期待する Windows の版。
    pub expected: Version,
    /// モジュールの名前。
    pub module: Name,
    /// 名前の付いた入口 (残る名前、残らない名前の順)。
    pub names: Names,
    /// 序数ごとの入口。
    pub entries: Entries,
    /// 参照するモジュールの名前 (再配置の [`Target::Ordinal`]・[`Target::Named`] の番号が指す)。
    pub modules: Vec<Name>,
    /// 資源 (表の順)。
    pub resources: Vec<Resource>,
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
