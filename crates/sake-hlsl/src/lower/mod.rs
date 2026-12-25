//! 型の付いた式と文を、実機の命令の並びに落とす。

mod algebra;
mod allocate;
mod attribute;
mod bind;
mod build;
mod call;
mod clean;
mod code;
mod constant;
mod convert;
mod definition;
mod doubt;
mod emit;
mod ending;
mod entry;
mod field;
mod flow;
mod half;
mod intrinsic;
mod join;
mod lack;
mod layout;
mod live;
mod matrix;
mod order;
mod output;
mod pack;
mod precise;
mod reform;
mod repeat;
mod sample;
mod scan;
mod semantic;
mod signature;
mod statistics;
mod special;
mod storage;
mod switching;
mod texture;
mod value;

use crate::Refusal;
use std::collections::BTreeMap;
use std::rc::Rc;

use sake_shader::preprocess::Place;
use crate::tree::{Expr, Program};
use self::build::Builder;
use self::call::Called;
use self::code::{Cell, Copies, Fetch, Op};
use self::flow::{Env, Frame, Path};
pub(super) use self::entry::{Ask, Failed, lower};
pub(super) use self::signature::{Stage, Target};
use self::lack::{Lack, Wrote};
use self::precise::Precise;
use self::signature::Element;

/// 落とすのを止めた訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stuck {
    /// この変数を、添え字で読み書きする並びに置いてやり直す。
    Array(usize),
    /// 誤りを書いた。
    Wrong,
    /// 実機で確かめていない形。
    Refused(Refusal),
}

/// 落とす途中の状態。
#[derive(Clone, Debug)]
pub(super) struct Lower<'a> {
    program: &'a Program,
    target: Target,
    /// 入口の関数の番号。
    entry: usize,
    build: Builder,
    env: Env,
    path: Path,
    /// 後で写しを入れる穴。
    holes: Vec<Copies>,
    /// `break` と `continue` の行き先。
    frames: Vec<Frame<'a>>,
    /// 飛ばす印の変数と、立てた範囲の深さ。
    flags: Vec<(usize, usize)>,
    /// 呼び出し中の関数。
    calls: Vec<Called>,
    /// 作った印の数。
    made: usize,
    /// `cbuffer` に置いた変数の、`cbuffer` の番号とバイトの位置。
    seats: &'a BTreeMap<usize, (usize, u32)>,
    /// 添え字で読み書きする並びに置いた変数の、並びの番号とレジスタの数。
    arrays: &'a BTreeMap<usize, (usize, u32)>,
    /// 指定の無い行列を横に置く。
    row: bool,
    /// 出力。
    outputs: &'a [Element],
    /// 出力の行ごとの、どこかで書いた成分。
    wrote: Vec<Wrote>,
    /// 書いた誤りと警告。
    notes: Vec<Note>,
    /// 今の文の位置。
    current: Place,
    /// 隣の画素との差を使う所。
    slopes: Vec<Place>,
    /// 補間しない入力のレジスタ。
    flats: Vec<u32>,
    /// 繰り返しの頭の成分に写す値。
    copied: BTreeMap<(usize, u8), Vec<Cell>>,
    /// 決まっていない値の出所。
    lacks: Vec<Lack>,
    /// 出力に写す、決まっていない成分。
    lost: Vec<Cell>,
    /// `earlydepthstencil`
    early: bool,
    /// 対象に命令の無い最初の式の位置。
    homeless: Option<Place>,
    /// 最適化をする。
    eager: bool,
    /// `precise` の付いた値に流れ込む変数と関数。
    precise: Rc<Precise>,
}

/// 誤りか警告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note {
    /// 位置。ソースの所を指さなければ無い。
    pub(crate) place: Option<Place>,
    /// 誤りか。偽なら警告。
    pub(crate) wrong: bool,
    /// 番号。
    pub(crate) code: &'static str,
    /// 文。
    pub(crate) text: String,
}

impl Lower<'_> {
    /// 誤りを書く。
    ///
    /// # 契約
    /// - 後: 誤りを書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Place, &str, String) -> Stuck)]
    pub(super) fn wrong(&mut self, place: Place, code: &'static str, text: String) -> Stuck {
        self.notes.push(Note::wrong(place, code, text));
        Stuck::Wrong
    }

    /// 対象に命令の無い式の、仮の値。他に誤りが無ければ誤りになる。
    ///
    /// # 契約
    /// - 後: 対象に命令の無い式の、仮の値。他に誤りが無ければ誤りになる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Vec<Cell>)]
    fn unmapped(&mut self, expr: &Expr) -> Vec<Cell> {
        self.homeless.get_or_insert(expr.place);
        self.build.fetch(Op::SAMPLE_INFO, layout::count(&expr.kind), &[], Fetch::default())
    }

    /// 警告を書く。同じ警告は1度だけ書く。
    ///
    /// # 契約
    /// - 後: 警告を書く。同じ警告は1度だけ書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Place, &str, String) -> ())]
    pub(super) fn warn(&mut self, place: Place, code: &'static str, text: String) {
        let note = Note { place: Some(place), wrong: false, code, text };
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    /// 新しい隠れた変数。
    ///
    /// # 契約
    /// - 後: 新しい隠れた変数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self) -> usize)]
    pub(super) fn flag(&mut self) -> usize {
        let number = self.program.variables.len().saturating_add(self.made);
        self.made = self.made.saturating_add(1);
        self.env.insert(number, vec![Cell::word(0)]);
        number
    }
}
