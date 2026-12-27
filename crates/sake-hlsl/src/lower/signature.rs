//! 入口の関数の入力と出力の署名。

use crate::numbers::{short, small};
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Scalar, Semantic, Shape, Type};
use crate::usage::{Usage, Word};
use crate::lower::convert::{Sort, sort};
use crate::lower::layout;
use crate::lower::semantic::Role;
mod packing;

/// シェーダーの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// 画素。
    Pixel,
    /// 頂点。
    Vertex,
}

/// 対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    /// 種類。
    pub(crate) stage: Stage,
    /// 大きい番号。
    pub(crate) major: u8,
    /// 小さい番号。
    pub(crate) minor: u8,
}

impl Target {
    /// `ps_5_0` のような名前。
    ///
    /// # 契約
    /// - 後: `ps_5_0` のような名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> String)]
    pub(crate) fn name(self) -> String {
        let stage = match self.stage {
            Stage::Pixel => "ps",
            Stage::Vertex => "vs",
        };
        format!("{stage}_{}_{}", self.major, self.minor)
    }
}

/// 署名の1つの行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Element {
    /// 意味の名前。
    pub(super) name: Vec<u8>,
    /// 意味の番号。
    pub(super) index: u32,
    /// レジスタ。深さなら無い。
    pub(super) register: Option<u32>,
    /// レジスタの最初の成分。
    pub(super) first: u8,
    /// 役目。
    pub(super) role: Role,
    /// 元の型。
    pub(super) scalar: Scalar,
    /// 補間の仕方の番号。
    pub(super) mode: u32,
    /// 値の持ち主の、成分ごとの番号。
    pub(super) cells: Vec<usize>,
    /// 持ち主: 引数の変数の番号。答えなら無い。
    pub(super) owner: Option<usize>,
    /// 一緒に続けて置く行の組の番号。
    group: usize,
    /// 意味の名前を外から貰った構造体の番号。
    block: Option<usize>,
    /// 構造体の先頭で、新しいレジスタから始めるか。
    fresh: bool,
    /// 使う成分。
    pub(super) used: u8,
    /// 持ち主の位置。
    pub(super) place: Place,
    /// 意味の名前の位置。
    pub(super) mark: Place,
    /// 書かれた意味の名前。
    written: Vec<u8>,
    /// 書かれた番号。
    number: u32,
}

/// 並びを作る途中。
#[derive(Debug, Default)]
pub(super) struct Rows {
    /// 行。
    pub(super) all: Vec<Element>,
    groups: usize,
    /// 意味の名前を外から貰った構造体の数。
    blocks: usize,
    /// 今いる、意味の名前を外から貰った構造体。
    block: Option<usize>,
    /// 同じ意味の行をもう置いた行: その番号と、行。
    pub(super) twins: Vec<(usize, Element)>,
}

/// 補間の仕方の番号。
///
/// # 契約
/// - 後: 補間の仕方の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Usage, Scalar) -> u32)]
fn mode(usage: Usage, scalar: Scalar) -> u32 {
    if usage.has(Word::Flat) || sort(scalar) != Sort::Real {
        return 1;
    }
    match (usage.has(Word::Screen), usage.has(Word::Centroid), usage.has(Word::Sample)) {
        (false, _, true) => 6,
        (true, _, true) => 7,
        (false, true, false) => 3,
        (true, true, false) => 5,
        (true, false, false) => 4,
        (false, false, false) => 2,
    }
}

impl Element {
    /// 誤りの文に書く意味の名前。
    ///
    /// # 契約
    /// - 後: 誤りの文に書く意味の名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> String)]
    pub(super) fn title(&self) -> String {
        if self.number == self.index { String::from_utf8_lossy(&self.written).into_owned() } else { format!("{}{}", String::from_utf8_lossy(&self.name), self.index) }
    }

    /// 成分の印。
    ///
    /// # 契約
    /// - 後: 成分の印 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> u8)]
    pub(super) fn mask(&self) -> u8 {
        let width = short(self.cells.len()).min(4);
        (0..width).fold(0_u8, |sum, lane| sum | 1_u8.wrapping_shl(lane.saturating_add(u32::from(self.first))))
    }

    /// 署名に書く、元の型の番号。
    ///
    /// # 契約
    /// - 後: 署名に書く、元の型の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn component(&self) -> u32 {
        match sort(self.scalar) {
            Sort::Bool | Sort::Uint => 1,
            Sort::Int => 2,
            Sort::Real => 3,
        }
    }
}

impl Rows {
    /// 同じ構造体から来て、同じレジスタに続けて並ぶ行を1つにする。
    ///
    /// # 契約
    /// - 後: 同じ構造体から来て、同じレジスタに続けて並ぶ行を1つにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> ())]
    fn joined(&mut self) {
        let mut made: Vec<Element> = Vec::new();
        let mut places = Vec::new();
        for own in core::mem::take(&mut self.all) {
            let mate = made.iter().position(|one| {
                let next = small(one.cells.len()).saturating_add(one.first);
                own.block.is_some() && one.block == own.block && one.register.is_some() && one.register == own.register && next == own.first
            });
            if let Some((at, one)) = mate.and_then(|at| Some((at, made.get_mut(at)?))) {
                one.cells.extend(own.cells);
                places.push(at);
            } else {
                places.push(made.len());
                made.push(own);
            }
        }
        self.all = made;
        for (at, _) in &mut self.twins {
            *at = places.get(*at).copied().absent(Absent::PastEnd, *at);
        }
    }
}

/// 使ったレジスタ。
#[derive(Clone, Copy, Debug)]
struct Taken {
    /// 初めから使った成分の数。
    lanes: usize,
    /// その手前で、空いている成分の印。
    holes: u8,
    /// 補間の仕方の番号。
    mode: u32,
    /// 最後に置いた行の役目。
    role: Role,
}

/// 行 `own` から始まる、高さ `tall`、幅 `widest` の組の入る所: レジスタと最初の成分。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 行 `own` から始まる、高さ `tall`、幅 `widest` の組の入る所: レジスタと最初の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Taken], &Element, usize, usize) -> Option<(usize, usize)>)]
fn vacancy(taken: &[Taken], own: &Element, tall: usize, widest: usize) -> Option<(usize, usize)> {
    let fits = |one: &Taken| one.mode == own.mode && joins(one.role, own.role);
    if tall > 1 {
        for (at, all) in taken.windows(tall).enumerate() {
            let lanes = all.iter().fold(0, |most, one| one.lanes.max(most));
            if all.iter().all(fits) && lanes.saturating_add(widest) <= 4 {
                return Some((at, lanes));
            }
        }
        return None;
    }
    let field = |lane: usize| (lane..lane.saturating_add(widest)).fold(0_u8, |mask, at| mask | 1_u8.wrapping_shl(short(at)));
    let mut least: Option<(usize, usize)> = None;
    for (at, one) in taken.iter().enumerate() {
        if !fits(one) {
            continue;
        }
        if let Some(lane) = (0..one.lanes).find(|&lane| one.holes & field(lane) == field(lane)) {
            return Some((at, lane));
        }
        if one.lanes.saturating_add(widest) <= 4 && least.is_none_or(|(_, lanes)| one.lanes < lanes) {
            least = Some((at, one.lanes));
        }
    }
    least
}

/// 役目 `last` の行の後ろに、役目 `next` の行を置けるか。
///
/// # 契約
/// - 後: 役目 `last` の行の後ろに、役目 `next` の行を置けるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Role, Role) -> bool)]
const fn joins(last: Role, next: Role) -> bool {
    match (last, next) {
        (Role::Plain, Role::Plain) => true,
        (Role::Named(2 | 3), Role::Named(own)) => own == 2 || own == 3,
        (Role::Plain | Role::Named(4 | 5), Role::Named(own)) => own == 4 || own == 5,
        (_, _) => false,
    }
}

/// 署名の区画の中身。
///
/// # 契約
/// - 後: 署名の区画の中身 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Element], bool) -> Vec<u8>)]
pub(super) fn section(rows: &[Element], output: bool) -> Vec<u8> {
    let mut sorted: Vec<&Element> = rows.iter().filter(|own| output || own.role.special().is_none()).collect();
    sorted.sort_by_key(|own| (own.register.absent(Absent::Omitted, u32::MAX), own.first));
    let count = short(sorted.len());
    let mut names: Vec<u8> = Vec::new();
    let mut known: Vec<(Vec<u8>, u32)> = Vec::new();
    let base = count.saturating_mul(24).saturating_add(8);
    let mut words = vec![count, 8];
    for own in sorted {
        let at = if let Some(one) = known.iter().find(|one| one.0 == own.name) {
            one.1
        } else {
            let at = base.saturating_add(short(names.len()));
            names.extend(&own.name);
            names.push(0);
            known.push((own.name.clone(), at));
            at
        };
        let mask = own.mask();
        let used = if output { !own.used & 15 } else { own.used };
        words.extend([at, own.index, own.role.number(), own.component(), own.register.absent(Absent::Omitted, u32::MAX), u32::from(mask) | (u32::from(used) << 8)]);
    }
    let mut made: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    made.extend(names);
    while made.len() & 3 != 0 {
        made.push(0xab);
    }
    made
}
