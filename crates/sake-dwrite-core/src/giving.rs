//! 集まり・家族・一覧・書体から、別のオブジェクトを渡す方法。区画を作るのと参照を足すのは殻で、[`Wanted`] で頼む。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::portable::{PortableArgs, WordOut};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::collections::{self, rows};
use crate::fonts::{Collections, FaceKey, FamilyRow, FontRow, Look, Texts};

pub mod calls;
pub mod faces;
pub mod factory;
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;

/// 家族と一覧と書体の置き場所: 持っている集まりと家族のポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Home {
    /// 書体の集まり。
    pub collection: u32,
    /// 書体の家族。
    pub family: u32,
}

/// 渡すもの。
#[derive(Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 持っているオブジェクトに参照を一つ足して、そのまま渡す。
    Held(u32),
    /// 地域ごとの文字列。
    Strings(Texts),
    /// 集まり `collection` の家族。集まりの参照を一つ持つ。
    Family {
        /// 書体の集まり。
        collection: u32,
        /// 表の家族。
        row: &'static FamilyRow,
    },
    /// 書体。集まりと家族の参照を一つずつ持つ。
    Font {
        /// 集まりと家族。
        home: Home,
        /// 書体。
        look: Look,
    },
    /// 書体の一覧。集まりと家族の参照を一つずつ持つ。
    List {
        /// 集まりと家族。
        home: Home,
        /// 書体の並び。
        fonts: Vec<Look>,
    },
    /// 集まりの新しい家族の書体。家族は書体だけが持つ。
    Found {
        /// 書体の集まり。
        collection: u32,
        /// 表の家族。
        row: &'static FamilyRow,
        /// 書体。
        look: Look,
    },
    /// 工場の、書体 `look` の実体。鍵の同じ実体が生きていればそれ。
    Face {
        /// 書体を引いた集まり。
        collection: u32,
        /// 書体。
        look: Look,
    },
    /// 工場が書体のファイルから作る、種類 `kind` の実体。鍵と種類の同じ実体が生きていればそれ。
    Made {
        /// 工場。
        factory: u32,
        /// 呼び出し元の書体のファイル。
        file: u32,
        /// 書体。
        look: Look,
        /// 実体の種類 (DWRITE_FONT_FACE_TYPE)。
        kind: u32,
    },
    /// プロセスで一つの、書体のファイルの読み手。
    Loader,
}

impl Ask for Wanted {
    /// 渡すオブジェクトのポインタ。
    type Reply = u32;
}

/// オブジェクトの表の、家族と一覧と書体の引き方。
pub trait Table: collections::Table {
    /// ポインタ `this` の家族の表の行と置き場所。
    fn family(&self, this: ComObject) -> Option<(&'static FamilyRow, Home)>;
    /// ポインタ `this` の一覧か家族の、置き場所と書体の並び。
    fn listed(&self, this: ComObject) -> Option<(Home, Vec<Look>)>;
    /// ポインタ `this` の書体と置き場所。
    fn font_in(&self, this: ComObject) -> Option<(Look, Home)>;
    /// 番地 `face` の書体の実体の鍵。
    fn face_key(&self, face: u32) -> Option<FaceKey>;
    /// ポインタ `this` の書体の実体のファイルのポインタ。
    fn face_file(&self, this: ComObject) -> Option<u32>;
    /// ポインタ `this` が書体のファイルか。
    fn holds_file(&self, this: ComObject) -> bool;
    /// ポインタ `this` が工場か。
    fn holds_factory(&self, this: ComObject) -> bool;
    /// ポインタ `this` の書体のファイルの行。
    fn file_row(&self, this: ComObject) -> Option<&'static FontRow>;
}

/// 方法が借りる、オブジェクトの表と呼び出し元のメモリと機械の書体。
pub struct Givers<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
    /// 機械の ANSI コードページの書体の集まり。
    pub machine: &'static Collections,
}

/// 方法の結末: 渡すものと出力先を頼むか、何も作らずに答える。
pub enum Choice {
    /// `out` へ渡す。
    Give(Wanted, WordOut),
    /// 出力先は NULL のまま答える。
    Refuse(u32),
}

/// 一つの方法が何を渡すか。
pub trait Gives {
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数を確かめ、出力先を NULL にして、渡すものを決める。
    ///
    /// # Errors
    /// 扱わない使い方。触れられない番地。
    fn choose(givers: &mut Givers<'_>, args: Self::Args) -> Result<Choice, Halt>;
}

/// `M` の渡し方の方法。
pub struct Give<M>(PhantomData<M>);

impl<M: Gives> Operation for Give<M> {
    type Args = M::Args;
    type State<'a> = Givers<'a>;
    type Ask = Wanted;
    type Next = WordOut;

    fn start(mut givers: Givers<'_>, args: M::Args) -> Result<Step<Wanted, WordOut>, Halt> {
        Ok(match M::choose(&mut givers, args)? {
            Choice::Give(wanted, out) => Step::Ask(wanted, out),
            Choice::Refuse(result) => Step::Done(Answer::new(result)),
        })
    }

    fn resume(mut givers: Givers<'_>, out: WordOut, address: u32) -> Result<Step<Wanted, WordOut>, Halt> {
        givers.guest.write(out.at(), &out.encoded(address))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

pub(crate) fn not_object() -> Halt {
    Halt::Refused(DwriteCase::NotObject.into())
}

impl Givers<'_> {
    pub(crate) fn emptied(&mut self, out: WordOut) -> Result<(), Halt> {
        self.guest.write(out.at(), &out.encoded(0))
    }

    pub(crate) fn families(&self, this: ComObject) -> Result<&'static [FamilyRow], Halt> {
        let (model, renewed) = self.table.collection(this).ok_or_else(not_object)?;
        Ok(rows(self.machine, model, renewed))
    }
}
