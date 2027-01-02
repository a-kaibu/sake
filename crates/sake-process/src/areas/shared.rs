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

/// 分け合う内容そのもの。置いた番地が違っても、同じ内容なら同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Content {
    /// 無名の内容。
    Anonymous {
        /// 作ったアドレス空間の通し番号。
        maker: u32,
        /// その空間の中の番号。
        number: u32,
    },
    /// System V の共有メモリの内容。
    Segment(u64),
    /// 輪の部分。
    Queue {
        /// 輪の番号。
        number: u64,
        /// 輪の中の部分。
        part: u32,
    },
    /// ファイルの内容を持つもの。
    File(u32),
}

impl SharedObject {
    /// 番地 `at` に置いた内容と、内容の中の位置。
    ///
    /// # 契約
    /// - 後: 内容と、置いた番地を引いた位置 (無名の内容は、分け合う全てが同じ番地に置くので番地のまま) @test(sake-process areas::tests::shared_content_ignores_where_it_was_placed)
    #[must_use]
    pub const fn content(self, at: u64) -> (Content, u64) {
        match self {
            SharedObject::Anonymous { maker, number } => (Content::Anonymous { maker, number }, at),
            SharedObject::Segment(Attachment { content, base, .. }) => (Content::Segment(content), at.wrapping_sub(base)),
            SharedObject::Queue(Queued { number, part, base, .. }) => (Content::Queue { number, part }, at.wrapping_sub(base)),
            SharedObject::File(View { object, base, .. }) => (Content::File(object), at.wrapping_sub(base)),
        }
    }

    /// この対応づけを通して書けるようにできるか。読むだけで開いたものは、できない。
    ///
    /// # 契約
    /// - 後: 読むだけで置いた共有メモリと、読むだけで開いたファイルは偽 @test(sake-process areas::tests::shared_content_ignores_where_it_was_placed)
    #[must_use]
    pub const fn may_write(self) -> bool {
        match self {
            SharedObject::Anonymous { .. } | SharedObject::Queue(_) => true,
            SharedObject::Segment(attached) => attached.writable,
            SharedObject::File(view) => view.writable,
        }
    }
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
