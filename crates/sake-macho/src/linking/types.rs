//! 動的リンカがする事と、読めない理由。

use crate::Refusal;

/// 読み込むライブラリ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Library<'a> {
    /// 名前 (`/usr/lib/libSystem.B.dylib` など)。
    pub name: &'a [u8],
    /// 無くてもよい (`LC_LOAD_WEAK_DYLIB`)。
    pub weak: bool,
}

/// 取り込む名前をどこから探すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// [`Linking::libraries`] のこの位置のライブラリ。
    Library(usize),
    /// このファイル自身。
    Itself,
    /// 実行ファイル。
    Executable,
    /// 読み込んだ順に全部。
    Flat,
    /// 弱い定義を、読み込んだ順に全部。
    Weak,
}

/// 取り込む名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Import<'a> {
    /// 探す場所。
    pub source: Source,
    /// 無くてもよい (番地は 0 になる)。
    pub weak: bool,
    /// 名前 (`_write` など)。
    pub name: &'a [u8],
}

/// 書き込む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// ファイルの決めた番地。置いた所へずらした分を足す。
    Rebase(u64),
    /// [`Linking::imports`] の `import` 番目の番地に `addend` を足したもの (2^64 で回る)。
    Bind {
        /// [`Linking::imports`] の位置。
        import: usize,
        /// 足す数。
        addend: u64,
    },
}

/// 一か所の書き換え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixup {
    /// ファイルの決めた番地 (ずらす前)。8 バイトを書く。
    pub at: u64,
    /// 書く値。
    pub value: Value,
}

/// スレッドごとの変数の始まりの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Template {
    /// 始まりの番地 (ずらす前)。
    pub start: u64,
    /// 一つのスレッドの塊の長さ。
    pub len: u64,
    /// 塊の番地を揃える数 (2 の冪)。
    pub align: u64,
}

/// 動的リンカがする事。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Linking<'a> {
    /// 読み込むライブラリ。指定の順。
    pub libraries: Vec<Library<'a>>,
    /// 取り込む名前。
    pub imports: Vec<Import<'a>>,
    /// 書き換える所。
    pub fixups: Vec<Fixup>,
    /// スレッドごとの変数があれば、その始まりの値。
    pub thread_local: Option<Template>,
}

/// 読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlinkable {
    /// 実行ファイルでない。
    File(Refusal),
    /// ロードコマンドが欄に足りないか、ファイルの先頭を持つセグメントが無い。
    Commands,
    /// 書き換えの表が壊れている。
    Chain,
    /// 知らない版の表か、番地の形。
    Format(u32),
    /// 動的リンカが入口の前後で関数を呼ぶか、スレッドごとの変数を作るセクションがある (値は種類)。
    Section(u8),
}
