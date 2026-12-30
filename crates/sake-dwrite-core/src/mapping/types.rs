//! 方法が借りるものと、殻への頼みと答え。

use sake_font::sysface::FontFile;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::step::Ask;

use super::Asking;
use crate::collections;
use crate::fallback::{Fallbacks, Tongue};
use crate::fonts::{Collections, FamilyRow, Look};

/// 代わりの書体の決まりと集まりの表。
pub trait Table: collections::Table {
    /// ポインタ `this` が代わりの書体の決まりなら、その工場。
    fn fallback_factory(&self, this: ComObject) -> Option<u32>;
    /// 工場 `factory` が更新を確かめたか。工場でなければ `None`。
    fn renewed(&self, factory: u32) -> Option<bool>;
}

/// 方法が借りるもの。
pub struct Mapper<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 機械の代わりの書体の表。
    pub fallbacks: &'static Fallbacks,
    /// 利用者の地域の言語。
    pub user: Tongue,
    /// 機械の書体の集まり。
    pub machine: &'static Collections,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 殻への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seek {
    /// 渡し手 `source` の方法 `asking` を呼ぶ。`position` は文字列か地域を尋ねる位置。
    Source {
        /// 渡し手。
        source: u32,
        /// 方法。
        asking: Asking,
        /// 位置。
        position: u32,
    },
    /// 私用の文字に書体が無かった。プロセスで初めてなら最後のエラーを ERROR_FILE_NOT_FOUND にする。
    Private,
    /// 集まり (無ければ工場のいつもの集まり) の家族の書体を新しく作る。集まりと家族の参照は書体だけが持つ。
    Font {
        /// 工場。
        factory: u32,
        /// 集まり。
        collection: Option<u32>,
        /// 家族。
        row: &'static FamilyRow,
        /// 書体。
        look: Look,
    },
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sought {
    /// 渡し手の方法の結果と、渡した中身を読み戻したもの。
    Answered {
        /// 結果。
        result: u32,
        /// 中身。
        contents: Vec<Vec<u8>>,
    },
    /// 作ったポインタ (作らない頼みは 0)。
    Made(u32),
}

impl Ask for Seek {
    type Reply = Sought;
}
