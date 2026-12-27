//! 呼び出し側とやり取りする型。

use super::Method;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// FDIERROR の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Fault {
    /// 書庫を開けない。
    #[save(1)]
    NotFound,
    /// 書庫でない。
    #[save(2)]
    NotCabinet,
    /// 受けない版。
    #[save(3)]
    Version,
    /// 壊れた書庫。
    #[save(4)]
    Corrupt,
    /// 置き場を得られない。
    #[save(5)]
    Alloc,
    /// 受けない圧縮の種類。
    #[save(6)]
    Compression,
    /// 展開できない。
    #[save(7)]
    Decompress,
    /// 書けない。
    #[save(8)]
    Target,
    /// 前の書庫と予備の場所が違う。
    #[save(9)]
    Reserve,
    /// 次の書庫の組か順が違う。
    #[save(10)]
    WrongCabinet,
    /// 呼び出し側が止めた。
    #[save(11)]
    Abort,
}

/// HFDI が呼び出しをまたいで持つ置き場。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Buffers {
    /// 見出しの予備の場所の大きさ。
    #[save(1)]
    pub(super) header_size: u32,
    /// 見出しの予備の場所の置き場 (無ければ 0)。
    #[save(2)]
    pub(super) header_at: u32,
    /// 初めの書庫のまとまりとブロックの予備の大きさ。
    #[save(3)]
    pub(super) sizes: Option<[u8; 2]>,
    /// まとまりの見出しの置き場 (無ければ 0)。
    #[save(4)]
    pub(super) folder_at: u32,
    /// ブロックの見出しの置き場 (無ければ 0)。
    #[save(5)]
    pub(super) data_at: u32,
    /// 作業の置き場の方式。
    #[save(6)]
    pub(super) method: Option<Method>,
    /// 作業の置き場。
    #[save(7)]
    pub(super) work: Vec<u32>,
    /// 作業の置き場を得たまとまりの typeCompress。上のビットだけが違っても作り直す (guest/fdilzx.golden の first.byte)。
    #[save(8, absent = None)]
    pub(super) kind: Option<u16>,
}

impl Buffers {
    /// 返すべき置き場の番地。
    #[must_use]
    pub fn owned(&self) -> Vec<u32> {
        let mut owned = self.work.clone();
        for at in [self.folder_at, self.data_at, self.header_at] {
            if at != 0 {
                owned.push(at);
            }
        }
        owned
    }
}

/// ゲストのメモリから読む所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Load {
    /// 番地。
    #[save(1)]
    pub at: u32,
    /// 長さ。
    #[save(2)]
    pub len: u32,
}

/// ゲストのメモリへ書くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    /// 番地。
    pub at: u32,
    /// バイト。
    pub bytes: Vec<u8>,
}

/// 呼ぶゲストの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// pfnopen。名前は [`SCRATCH`] に置いてある。
    Open,
    /// pfnread。
    Read {
        /// ファイル。
        file: u32,
        /// 受ける番地。
        at: u32,
        /// 長さ。
        len: u32,
    },
    /// pfnwrite。
    Write {
        /// ファイル。
        file: u32,
        /// 書く番地。
        at: u32,
        /// 長さ。
        len: u32,
    },
    /// pfnclose。
    Close {
        /// ファイル。
        file: u32,
    },
    /// pfnseek。
    Seek {
        /// ファイル。
        file: u32,
        /// 位置。
        offset: u32,
        /// 基準 (0 は先頭、1 は今の位置)。
        origin: u32,
    },
    /// pfnalloc。
    Alloc {
        /// 大きさ。
        size: u32,
    },
    /// pfnfree。
    Free {
        /// 番地。
        at: u32,
    },
    /// pfnfdin。構造体は [`NOTE`] にある。
    Notify {
        /// 知らせの種類。
        kind: u32,
    },
    /// pfnfdid。構造体は [`DECRYPT`] にある。
    Decrypt,
}

/// 扱わない書庫。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Quantum のまとまり。
    Quantum,
}

/// 次の一手。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// `stores` を書いて `call` を呼び、戻ったら `loads` を読んで [`Job::resume`] に渡す。
    Call {
        /// 呼ぶ前に書くもの。
        stores: Vec<Store>,
        /// 呼ぶ関数。
        call: Call,
        /// 戻った後に読む所。
        loads: Vec<Load>,
    },
    /// 終わり。`fault` があれば ERF に書いて FALSE、無ければ TRUE。
    Done {
        /// 失敗の番号と、版の誤りなら版。
        fault: Option<(Fault, u32)>,
    },
    /// 扱わない書庫。
    Refused(Refusal),
}

/// 呼んだ関数の答え。
#[derive(Clone, Copy, Debug)]
pub struct Reply<'a> {
    /// 戻り値。
    pub value: u32,
    /// 頼まれた所を読んだバイト (順)。
    pub loaded: &'a [Vec<u8>],
}

impl<'a> Reply<'a> {
    /// `at` 番目に読んだもの。
    pub(super) fn part(&self, at: usize) -> &'a [u8] {
        self.loaded.get(at).map(Vec::as_slice).absent(Absent::PastEnd, &[])
    }

    /// pfnread が読んだと答えた分。
    pub(super) fn read(&self) -> &'a [u8] {
        let all = self.part(0);
        match usize::try_from(self.value) {
            Ok(count) => all.get(..count).absent(Absent::OutOfRange, &[]),
            Err(core::num::TryFromIntError { .. }) => &[],
        }
    }

    /// pfnread が `N` バイトを読んだならその値。
    pub(super) fn array<const N: usize>(&self) -> Option<[u8; N]> {
        <[u8; N]>::try_from(self.read()).ok()
    }

    /// pfnread が `len` バイトを読んだならそのバイト。
    pub(super) fn exactly(&self, len: u32) -> Option<&'a [u8]> {
        if self.value == len { Some(self.read()) } else { None }
    }
}

/// FDICopy の引数のうち、手順が使うもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Order {
    /// HFDI のブロックの番地。
    #[save(1)]
    pub block: u32,
    /// 開く名前 (パスと書庫の名前をつないだもの。NUL は含まない)。
    #[save(2)]
    pub open: Vec<u8>,
    /// 書庫のパスの番地 (知らせの psz3)。
    #[save(3)]
    pub path: u32,
    /// pvUser。
    #[save(4)]
    pub user: u32,
    /// 復号の関数が渡された。
    #[save(5)]
    pub decrypt: bool,
    /// 書庫のパス (次の書庫を開くとき)。
    #[save(6, absent = Vec::new())]
    pub folder_path: Vec<u8>,
}

impl Fault {
    /// ERF の erfOper に書く FDIERROR の番号。
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::NotFound => 1,
            Self::NotCabinet => 2,
            Self::Version => 3,
            Self::Corrupt => 4,
            Self::Alloc => 5,
            Self::Compression => 6,
            Self::Decompress => 7,
            Self::Target => 8,
            Self::Reserve => 9,
            Self::WrongCabinet => 10,
            Self::Abort => 11,
        }
    }
}
