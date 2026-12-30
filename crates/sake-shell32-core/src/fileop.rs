//! `SHFileOperation` の機能と旗の読み取り、元と行き先の組み合わせ方、同じ名前が在るときの新しい名前。
//! 規則は guest/shfileop.golden。

use sake_winapi::word::Word;
use sake_num::{Absent, OrAbsent as _};

/// `*`。
const STAR: u16 = 0x2A;
/// `?`。
const QUESTION: u16 = 0x3F;
/// `.`。
const DOT: u16 = 0x2E;
/// `\`。
const BACKSLASH: u16 = 0x5C;

/// 何をするか (wFunc)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    /// FO_MOVE。
    Move,
    /// FO_COPY。
    Copy,
    /// FO_DELETE。
    Delete,
    /// FO_RENAME。
    Rename,
}

impl Function {
    /// wFunc の値の機能。
    ///
    /// # 契約
    /// - 後: 1 から 4 の値だけ機能を持つ
    #[must_use]
    pub const fn of(value: u32) -> Option<Function> {
        match value {
            1 => Some(Function::Move),
            2 => Some(Function::Copy),
            3 => Some(Function::Delete),
            4 => Some(Function::Rename),
            _ => None,
        }
    }
}

/// FOF_MULTIDESTFILES。
const MULTI: u16 = 0x0001;
/// FOF_SILENT (進みの窓を出さない)。
const SILENT: u16 = 0x0004;
/// FOF_RENAMEONCOLLISION。
const RENAME_ON_COLLISION: u16 = 0x0008;
/// FOF_NOCONFIRMATION (確かめる窓は「すべてはい」で答える)。
const NO_CONFIRMATION: u16 = 0x0010;
/// FOF_ALLOWUNDO (消したものはごみ箱へ移る。元の場所から無くなるのは同じ)。
const ALLOW_UNDO: u16 = 0x0040;
/// FOF_FILESONLY (ワイルドカードはファイルだけに当たる)。
const FILES_ONLY: u16 = 0x0080;
/// FOF_SIMPLEPROGRESS (進みの窓の書き方)。
const SIMPLE_PROGRESS: u16 = 0x0100;
/// FOF_NOCONFIRMMKDIR。
const NO_CONFIRM_MKDIR: u16 = 0x0200;
/// FOF_NOERRORUI。
const NO_ERROR_UI: u16 = 0x0400;

/// 呼び出しの旗のうち、答えを変えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags(u16);

impl Flags {
    /// fFlags の値を読む。
    ///
    /// # 契約
    /// - 後: 扱う旗だけから成り、窓を出さない旗 (確かめ・ディレクトリを作る確かめ・誤り) が揃うときだけ値を持つ
    #[must_use]
    pub const fn of(value: u16) -> Option<Flags> {
        const KNOWN: u16 = MULTI | SILENT | RENAME_ON_COLLISION | NO_CONFIRMATION | ALLOW_UNDO | FILES_ONLY | SIMPLE_PROGRESS | NO_CONFIRM_MKDIR | NO_ERROR_UI;
        const QUIET: u16 = NO_CONFIRMATION | NO_CONFIRM_MKDIR | NO_ERROR_UI;
        if value & !KNOWN == 0 && value & QUIET == QUIET { Some(Flags(value)) } else { None }
    }

    /// 行き先の並びを元の並びと一つずつ組にする旗があるか。
    #[must_use]
    pub const fn many_destinations(self) -> bool {
        self.0 & MULTI != 0
    }

    /// 在る名前を避けて新しい名前を作る旗があるか。
    #[must_use]
    pub const fn rename_on_collision(self) -> bool {
        self.0 & RENAME_ON_COLLISION != 0
    }

    /// ワイルドカードがディレクトリに当たらない旗があるか。
    #[must_use]
    pub const fn files_only(self) -> bool {
        self.0 & FILES_ONLY != 0
    }
}

/// 名前にワイルドカードがあるか。
///
/// # 契約
/// - 後: `*` か `?` を含むときだけ真
#[must_use]
pub fn wild(name: &[u16]) -> bool {
    name.iter().any(|unit| matches!(*unit, STAR | QUESTION))
}

/// 名前が区切りで終わるか (ディレクトリとして指す行き先)。
///
/// # 契約
/// - 後: 最後の単位が `\` のときだけ真
#[must_use]
pub fn ends_with_separator(name: &[u16]) -> bool {
    name.last() == Some(&BACKSLASH)
}

/// 元の並びと行き先の並びの組み合わせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairing {
    /// 元の一つに行き先の一つ。
    Pairs,
    /// 一つの行き先を全ての元で使う。
    Single,
}

/// 名前の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// 元の数。
    pub sources: usize,
    /// 行き先の数。
    pub destinations: usize,
}

/// 旗と数から組み合わせ方を決める。
///
/// # 契約
/// - 後: 行き先が一つなら `Single`。FOF_MULTIDESTFILES で行き先が二つ以上で元と同じ数なら `Pairs`。他は `None`
#[must_use]
pub const fn pairing(flags: Flags, counts: Counts) -> Option<Pairing> {
    let Counts { sources, destinations } = counts;
    if destinations == 1 {
        Some(Pairing::Single)
    } else if flags.many_destinations() && destinations >= 2 && destinations == sources {
        Some(Pairing::Pairs)
    } else {
        None
    }
}

/// 一つの行き先へ写すか移すときの、元の並びと行き先の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Situation {
    /// 行き先がディレクトリとして在る。
    pub destination_is_directory: bool,
    /// 行き先の名前が区切りで終わる。
    pub trailing_separator: bool,
    /// 元が二つ以上ある。
    pub several_sources: bool,
    /// 元にワイルドカードがある。
    pub wildcard: bool,
}

/// 元をディレクトリの中へ置くか、行き先の名前そのものにするか。
///
/// # 契約
/// - 後: どれか一つでも当てはまれば中へ置く
#[must_use]
pub const fn into_directory(situation: Situation) -> bool {
    situation.destination_is_directory || situation.trailing_separator || situation.several_sources || situation.wildcard
}

/// 同じ名前が在るときの `attempt` 番目 (1 から) の新しい名前: 拡張子の前に ` - Copy` か ` - Copy (n)` を足す。
///
/// # 契約
/// - 後: 拡張子 (最後の `.` から後ろ。先頭の `.` は拡張子にしない) は残り、他の部分は元の名前の後ろに足す
#[must_use]
pub fn copy_name(name: &[u16], attempt: u32) -> Vec<u16> {
    let dot = name.iter().rposition(|unit| *unit == DOT).filter(|at| *at > 0).absent(Absent::NotFound, name.len());
    let (stem, extension) = name.split_at_checked(dot).absent(Absent::PastEnd, (name, &[]));
    let mut made = stem.to_vec();
    made.extend(" - Copy".encode_utf16());
    if attempt > 1 {
        made.extend(format!(" ({attempt})").encode_utf16());
    }
    made.extend_from_slice(extension);
    made
}

#[cfg(test)]
mod tests;

/// SHFILEOPSTRUCT の欄の位置。32 ビットは詰めて並び、64 ビットは番地の幅に揃う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 読む大きさ (fFlags の終わりまでより後ろの欄を含む)。
    pub size: usize,
    /// wFunc の位置。
    pub function: usize,
    /// pFrom の位置。
    pub from: usize,
    /// pTo の位置。
    pub to: usize,
    /// fFlags の位置。
    pub flags: usize,
    /// fAnyOperationsAborted の位置。
    pub aborted: u32,
    /// hNameMappings の位置。
    pub mappings: u32,
}

impl Layout {
    /// 番地 `base` の構造体の、fAnyOperationsAborted と hNameMappings の番地。
    #[must_use]
    pub const fn written(self, base: u32) -> [u32; 2] {
        [base.wrapping_add(self.aborted), base.wrapping_add(self.mappings)]
    }
}

/// 幅 `word` の SHFILEOPSTRUCT の欄の位置。
#[must_use]
pub const fn layout(word: Word) -> Layout {
    match word {
        Word::Narrow => Layout { size: 30, function: 4, from: 8, to: 12, flags: 16, aborted: 18, mappings: 22 },
        Word::Wide => Layout { size: 56, function: 8, from: 16, to: 24, flags: 32, aborted: 36, mappings: 40 },
    }
}

/// 構造体の `at` の 4 バイトの欄。欄が中身の後ろにあれば 0。
#[must_use]
pub fn field(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes.get(at..).and_then(<[u8]>::first_chunk).copied().absent(Absent::PastEnd, [0; 4]))
}

/// 構造体の `at` の番地の欄。4 GiB を超える番地は、読めない番地 (すべて 1) にする。
#[must_use]
pub fn pointer(bytes: &[u8], at: usize, word: Word) -> u32 {
    match word {
        Word::Narrow => field(bytes, at),
        Word::Wide if field(bytes, at.saturating_add(4)) == 0 => field(bytes, at),
        Word::Wide => u32::MAX,
    }
}
