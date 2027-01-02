//! 複数の番地の使い方で分け合うものの名前。

/// 分け合うもの一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SharedObject {
    /// 無名の対応づけ。作ったアドレス空間の通し番号と、その空間の中の番号で、他のものと区別する。
    Anonymous {
        /// 作ったアドレス空間の通し番号。
        maker: u32,
        /// その空間の中の番号。
        number: u32,
    },
    /// System V の共有メモリの対応づけ。
    Segment(Attachment),
    /// 利用者とカーネルが分け合う輪の対応づけ。
    Queue(Queued),
    /// ファイルの内容の対応づけ。
    File(View),
}

/// ファイルの内容を一度対応づけたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct View {
    /// ファイルの内容を持つものの番号。
    pub object: u32,
    /// ファイルの先頭に当たる番地 (番地の空間で一周する)。
    pub base: u64,
    /// 書けるように開いた記述子で対応づけた。
    pub writable: bool,
}

/// 輪の一つの部分を対応づけたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Queued {
    /// 輪の番号。
    pub number: u64,
    /// 輪の中の部分。
    pub part: u32,
    /// `mmap` で部分の先頭を指した位置。
    pub offset: u64,
    /// 部分の先頭を置いた番地。
    pub base: u64,
}

/// System V の共有メモリを一度対応づけたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Attachment {
    /// 組の番号。
    pub segment: u32,
    /// 組の内容の番号。組の番号は名前空間ごとに重なるので、内容はこれで引く。
    pub content: u64,
    /// 組を作った時の鍵。
    pub key: u32,
    /// 組の先頭を置いた番地。
    pub base: u64,
    /// 書けるように対応づけた。
    pub writable: bool,
}
