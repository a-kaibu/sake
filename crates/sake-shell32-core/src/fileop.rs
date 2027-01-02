//! `SHFileOperation` の機能と旗の読み取り、同じ名前が在るときの新しい名前。元と行き先の組み合わせ方は [`pairing`]、
//! 構造体の欄と名前の対応表は [`layout`]。規則は guest/shfileop.golden と guest/shfileop2.golden。

use sake_num::{Absent, OrAbsent as _};

pub mod calls;
pub mod layout;
pub mod pairing;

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
/// FOF_RENAMEONCOLLISION。
const RENAME_ON_COLLISION: u16 = 0x0008;
/// FOF_NOCONFIRMATION (確かめる窓は「すべてはい」で答える)。
const NO_CONFIRMATION: u16 = 0x0010;
/// FOF_ALLOWUNDO (消したものはごみ箱へ移る。元の場所から無くなるのは同じ)。
const ALLOW_UNDO: u16 = 0x0040;
/// FOF_WANTMAPPINGHANDLE。
const WANT_MAPPINGS: u16 = 0x0020;
/// FOF_FILESONLY (ワイルドカードはファイルだけに当たる)。
const FILES_ONLY: u16 = 0x0080;
/// FOF_NOCONFIRMMKDIR。
const NO_CONFIRM_MKDIR: u16 = 0x0200;
/// FOF_NOERRORUI。
const NO_ERROR_UI: u16 = 0x0400;
/// FOF_WANTNUKEWARNING。
const WANT_NUKE_WARNING: u16 = 0x4000;

/// 呼び出しの旗のうち、答えを変えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags(u16);

impl Flags {
    /// fFlags の値を読む。16 ビットの全ての旗が扱える (FOF_NORECURSION・FOF_NOCOPYSECURITYATTRIBS・
    /// FOF_NO_CONNECTED_ELEMENTS・FOF_NORECURSEREPARSE・FOF_CONFIRMMOUSE は答えを変えない、guest/shfileop2.golden)。
    #[must_use]
    pub const fn of(value: u16) -> Flags {
        Flags(value)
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

    /// 避けて作った名前の対応表を返す旗があるか。
    #[must_use]
    pub const fn want_mappings(self) -> bool {
        self.0 & WANT_MAPPINGS != 0
    }

    /// ワイルドカードがディレクトリに当たらない旗があるか。
    #[must_use]
    pub const fn files_only(self) -> bool {
        self.0 & FILES_ONLY != 0
    }

    /// 確かめる窓を出さずに行う操作か。
    ///
    /// # 契約
    /// - 後: 消すのは FOF_NOCONFIRMATION があり FOF_WANTNUKEWARNING (消し切る前の窓) が無いときか、ごみ箱へ移すとき。
    ///   上書きは FOF_NOCONFIRMATION、ディレクトリを作るのは FOF_NOCONFIRMMKDIR があるとき
    #[must_use]
    pub const fn silent_about(self, question: Question) -> bool {
        match question {
            Question::Delete => self.0 & NO_CONFIRMATION != 0 && (self.0 & WANT_NUKE_WARNING == 0 || self.0 & ALLOW_UNDO != 0),
            Question::Overwrite => self.0 & NO_CONFIRMATION != 0,
            Question::MakeDirectory => self.0 & NO_CONFIRM_MKDIR != 0,
            Question::Failure => self.0 & NO_ERROR_UI != 0,
        }
    }
}

/// 旗が無いと窓で利用者に尋ねるか知らせる場面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// 消してよいか。
    Delete,
    /// 在るものを置き換えてよいか。
    Overwrite,
    /// 要るディレクトリを作ってよいか。
    MakeDirectory,
    /// 失敗の知らせ。
    Failure,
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

/// 同じ名前が在るときの `attempt` 番目 (1 から) の新しい名前: 拡張子の前に ` - Copy` か ` - Copy (n)` を足す。
///
/// # 契約
/// - 後: 拡張子 (最後の `.` から後ろ。先頭の `.` は拡張子にしない) は残り、他の部分は元の名前の後ろに足す
#[must_use]
pub fn copy_name(name: &[u16], attempt: u32) -> Vec<u16> {
    let (stem, extension) = split_extension(name);
    let mut made = stem.to_vec();
    made.extend(" - Copy".encode_utf16());
    if attempt > 1 {
        made.extend(format!(" ({attempt})").encode_utf16());
    }
    made.extend_from_slice(extension);
    made
}


/// 同じ行き先の衝突の `attempt` 番目 (1 から) に試す番号。`again` は、この呼び出しがその行き先の名前を避けるのが
/// 二度目以降か。そのときは ` - Copy (2)` を飛ばす (guest/shfileop2.golden の map same target)。
///
/// # 契約
/// - 後: 一度目は `attempt`、二度目以降は 2 番目から後ろが一つずれる
#[must_use]
pub const fn collision_attempt(attempt: u32, again: bool) -> u32 {
    if again && attempt >= 2 { attempt.saturating_add(1) } else { attempt }
}

/// 名前を変える先が在るときの `attempt` 番目 (1 から) の新しい名前: 拡張子の前に ` (attempt + 1)` を足す。
///
/// # 契約
/// - 後: 拡張子は [`copy_name`] と同じに残る
#[must_use]
pub fn numbered_name(name: &[u16], attempt: u32) -> Vec<u16> {
    let (stem, extension) = split_extension(name);
    let number = attempt.saturating_add(1);
    let mut made = stem.to_vec();
    made.extend(format!(" ({number})").encode_utf16());
    made.extend_from_slice(extension);
    made
}

/// 拡張子 (最後の `.` から後ろ。先頭の `.` は拡張子にしない) の前と後。
fn split_extension(name: &[u16]) -> (&[u16], &[u16]) {
    let dot = name.iter().rposition(|unit| *unit == DOT).filter(|at| *at > 0).absent(Absent::NotFound, name.len());
    name.split_at_checked(dot).absent(Absent::PastEnd, (name, &[]))
}

/// 道を塞ぐファイルが在るときに返す番号。`itself` は、ファイルが作るディレクトリそのものの場所に在るか。
///
/// # 契約
/// - 後: 作るディレクトリそのものがファイルなら DE_INVALIDFILES (0x7C)、上の段なら ERROR_PATH_NOT_FOUND (3)
#[must_use]
pub const fn blocked(itself: bool) -> u32 {
    if itself { 0x7C } else { 0x03 }
}

#[cfg(test)]
mod tests;
