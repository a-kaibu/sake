//! ファイルの開き方と、変え方と、一覧。

use super::*;

/// 読み手の閉じた出力への書き込み ([`Written::Unread`]) を、kome の要求の終端で表す失敗の番号。記憶域の失敗の番号
/// ([`StorageError::code`]) とは重ならない。
pub const UNREAD: kome::HostError = kome::HostError::new(u32::MAX);

/// ホストが開いたファイルの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileToken(pub u64);

/// 保存した側のホストの識別から、開き直したファイルの識別へ。保存を開く側が渡す ([`sake_save::read_with`])。
#[derive(Debug, Default)]
pub struct Reopened(pub BTreeMap<u64, FileToken>);

/// 保存した側のホストの識別は、読む側のホストでは別のファイルを指すので、読むと [`Reopened`] の引いた識別になる。
impl Save for FileToken {
    fn save(&self, out: &mut Writer) {
        self.0.save(out);
    }

    fn load(input: Part<'_>) -> Result<FileToken, LoadError> {
        let token = u64::load(input)?;
        let Reopened(files) = input.tables()?;
        files.get(&token).copied().ok_or(LoadError::Malformed)
    }
}

/// ファイルが無いときの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Create {
    /// 作らない。無ければ失敗する。
    Never,
    /// 無ければ作る。
    IfMissing,
    /// 必ず新しく作る。既にあれば失敗する。
    New,
}

/// 記憶域の名前の付いたものを作る・消す変更。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// ディレクトリを作る。
    CreateDirectory,
    /// ディレクトリを、上の無いディレクトリごと作る。
    CreateTree,
    /// ディレクトリを消す (空のときだけ)。
    RemoveDirectory,
    /// ファイルを消す。
    RemoveFile,
}

/// 名前の付いたものを別の名前へ移すか、ファイルの中身を別の名前へ写すか ([`Namespace::relocate`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relocate {
    /// 名前を変える (ファイルかディレクトリ、中のものごと)。開いているファイルの識別は移った先を指したまま。
    Move,
    /// ファイルの中身を写す (写す先が在れば、その名前と開いている識別のまま中身を置き換える)。
    Copy,
    /// 写す先を、元と同じ長さの 0 で埋めたファイルにする (CopyFileEx が中身を写す前の写し先)。他は [`Relocate::Copy`] と同じ。
    Reserve,
}

/// 移すか写すかと、移す先・写す先に在るファイルを置き換えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relocation {
    /// 移すか写すか。
    pub how: Relocate,
    /// 先に在るファイルを置き換える。
    pub replace: bool,
}

/// ディレクトリの中の一つ ([`Namespace::list`])。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Listed {
    /// 名前 (記憶域に置かれた綴りのまま)。
    pub name: Wtf8,
    /// 種類。
    pub kind: ListedKind,
}

/// ディレクトリの中のものの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ListedKind {
    /// ファイルとその長さ。
    File {
        /// 長さ (バイト)。
        len: u64,
    },
    /// ディレクトリ。
    Directory,
}

/// ファイルの開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenHow {
    /// 読むか。
    pub read: bool,
    /// 書くか。
    pub write: bool,
    /// 無いときの扱い。
    pub create: Create,
    /// 既にある内容を捨てるか。
    pub truncate: bool,
}

/// ファイルの見分け ([`Namespace::identify`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    /// 中身の番号。ホストの中で、同じ中身を指す名前は同じ番号。
    pub node: u64,
    /// 中身を指す名前の数 (GetFileInformationByHandle の nNumberOfLinks)。
    pub links: u32,
}

/// 開いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// ファイル。
    pub file: FileToken,
    /// 開く前から在ったか。
    pub existed: bool,
    /// 開いた後 (切り詰めた後) の長さ。
    pub len: u64,
    /// 同じ中身を指す名前が他にもあるか (ハードリンク)。
    pub linked: bool,
}
