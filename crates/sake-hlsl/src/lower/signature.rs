//! 入口の関数の入力と出力の署名。

use crate::numbers::{short, small};
use sake_num::host_len;
use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Scalar, Semantic, Shape, Type};
use crate::usage::{Usage, Word};
use crate::lower::convert::{Sort, sort};
use crate::lower::layout;
use crate::lower::semantic::Role;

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
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    pub(super) register: Option<u8>,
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

/// 意味の名前を、名前と番号に分ける。
///
/// # 契約
/// - 後: 意味の名前を、名前と番号に分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[u8]) -> (Vec<u8>, u32))]
pub(super) fn split(name: &[u8]) -> (Vec<u8>, u32) {
    let digits = name.iter().rev().take_while(|byte| byte.is_ascii_digit()).count();
    let (text, number) = name.split_at(name.len().saturating_sub(digits));
    (text.to_vec(), core::str::from_utf8(number).ok().and_then(|number| number.parse().ok()).unwrap_or(0))
}

/// 補間の仕方の番号。
///
/// # 契約
/// - 後: 補間の仕方の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self) -> String)]
    pub(super) fn title(&self) -> String {
        let written = String::from_utf8_lossy(&self.written);
        if split(&self.written).1 == self.index { written.into_owned() } else { format!("{}{}", String::from_utf8_lossy(&self.name), self.index) }
    }

    /// 成分の印。
    ///
    /// # 契約
    /// - 後: 成分の印 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self) -> u8)]
    pub(super) fn mask(&self) -> u8 {
        let width = short(self.cells.len()).min(4);
        (0..width).fold(0_u8, |sum, lane| sum | 1_u8.wrapping_shl(lane.saturating_add(u32::from(self.first))))
    }

    /// 署名に書く、元の型の番号。
    ///
    /// # 契約
    /// - 後: 署名に書く、元の型の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// 型 `kind` の、意味 `semantic` の行を足す。答えは次の番号。意味の名前の無い所があれば、その位置。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 型 `kind` の、意味 `semantic` の行を足す。答えは次の番号。意味の名前の無い所があれば、その位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Type, Option<(&Semantic, u32)>, Usage, (Option<usize>, usize, Place)) -> Result<u32, ()>)]
    pub(super) fn add(&mut self, kind: &Type, semantic: Option<(&Semantic, u32)>, usage: Usage, seat: (Option<usize>, usize, Place)) -> Result<u32, ()> {
        let (owner, from, place) = seat;
        if semantic.is_some() && self.block.is_none() && kind.innermost().as_struct().is_some() {
            self.block = Some(self.blocks);
            self.blocks = self.blocks.saturating_add(1);
            let made = self.add(kind, semantic, usage, seat);
            self.block = None;
            return made;
        }
        match &kind.kind {
            Kind::Struct(own) => {
                let start = self.all.len();
                let mut at = from;
                let mut next = semantic;
                for member in own.members() {
                    let usage = if member.usage == Usage::default() { usage } else { member.usage };
                    let given = next.or_else(|| member.semantic.as_ref().map(|own| (own, split(&own.name).1)));
                    let after = self.add(&member.kind, given, usage, (owner, at, place))?;
                    next = next.map(|(name, _)| (name, after));
                    at = at.saturating_add(layout::count(&member.kind));
                }
                if self.block.is_some() && let Some(own) = self.all.get_mut(start) {
                    own.fresh = true;
                }
                Ok(next.map_or(0, |(_, index)| index))
            }
            Kind::Array(element, count) => {
                let mut next = semantic;
                let width = layout::count(element);
                let group = self.groups;
                let start = self.all.len();
                for at in 0..*count {
                    let offset = host_len(at).saturating_mul(width);
                    let after = self.add(element, next, usage, (owner, from.saturating_add(offset), place))?;
                    next = next.map(|(name, _)| (name, after));
                }
                if self.block.is_none() && semantic.is_none() || element.as_struct().is_none() {
                    for own in self.all.iter_mut().skip(start) {
                        own.group = group;
                    }
                }
                self.groups = self.groups.max(group).saturating_add(1);
                Ok(next.map_or(0, |(_, index)| index))
            }
            Kind::Number(number) => {
                let (name, index) = semantic.ok_or(())?;
                let group = self.groups;
                self.groups = self.groups.saturating_add(1);
                let rows: Vec<Vec<usize>> = match number.shape {
                    Shape::Matrix(rows, columns) => {
                        let at = |row: u8, column: u8| from.saturating_add(usize::from(row.saturating_mul(columns).saturating_add(column)));
                        if layout::rows_first(*number, false) {
                            (0..rows).map(|row| (0..columns).map(|column| at(row, column)).collect()).collect()
                        } else {
                            (0..columns).map(|column| (0..rows).map(|row| at(row, column)).collect()).collect()
                        }
                    }
                    Shape::One | Shape::Vector(_) => vec![(from..from.saturating_add(usize::from(number.shape.size()))).collect()],
                };
                let mut next = index;
                for cells in rows {
                    self.all.push(Element {
                        name: split(&name.name).0,
                        index: next,
                        register: None,
                        first: 0,
                        role: Role::Plain,
                        scalar: number.scalar,
                        mode: mode(usage, number.scalar),
                        cells,
                        owner,
                        group,
                        block: self.block,
                        fresh: false,
                        used: 0,
                        place,
                        mark: name.place,
                        written: name.name.clone(),
                    });
                    next = next.saturating_add(1);
                }
                Ok(next)
            }
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) => Ok(semantic.map_or(0, |(_, index)| index)),
        }
    }

    /// レジスタを割り当てる。`tight` なら、空いた成分の一番多いレジスタに詰める。
    ///
    /// # 契約
    /// - 後: レジスタを割り当てる。`tight` なら、空いた成分の一番多いレジスタに詰める @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, bool) -> ())]
    pub(super) fn seat(&mut self, tight: bool) {
        let mut taken: Vec<Taken> = Vec::new();
        let mut groups: Vec<usize> = Vec::new();
        for own in self.all.iter().filter(|own| own.register.is_none() && own.role.special().is_none()) {
            if !groups.contains(&own.group) {
                groups.push(own.group);
            }
        }
        for group in groups {
            let mut members: Vec<&mut Element> = self.all.iter_mut().filter(|own| own.group == group && own.role.special().is_none()).collect();
            let widest = members.iter().map(|own| own.cells.len()).max().unwrap_or(4);
            let room = match members.as_slice() {
                [own, ..] if tight && !own.fresh && (members.len() == 1 || own.block.is_some()) => vacancy(&taken, own, members.len(), widest),
                _ => None,
            };
            let (start, first) = room.unwrap_or((taken.len(), 0));
            for (at, own) in members.iter_mut().enumerate() {
                let register = start.saturating_add(at);
                own.first = small(first);
                own.register = u8::try_from(register).ok();
                let lanes = first.saturating_add(own.cells.len());
                let before = taken.get(register).map_or((0, 0), |one| (one.lanes, one.holes));
                let skipped = (before.0..first).fold(before.1, |holes, lane| holes | 1_u8.wrapping_shl(short(lane)));
                let next = Taken { lanes: lanes.max(before.0), holes: skipped & !own.mask(), mode: own.mode, role: own.role };
                match taken.get_mut(register) {
                    Some(slot) => *slot = next,
                    None => taken.push(next),
                }
            }
        }
        for (at, own) in &mut self.twins {
            if let Some(first) = self.all.get(*at) {
                (own.register, own.first) = (first.register, first.first);
            }
        }
        self.joined();
    }

    /// 同じ構造体から来て、同じレジスタに続けて並ぶ行を1つにする。
    ///
    /// # 契約
    /// - 後: 同じ構造体から来て、同じレジスタに続けて並ぶ行を1つにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
            *at = places.get(*at).copied().unwrap_or(*at);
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
// Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
#[flux_rs::trusted]
#[flux_rs::spec(fn(&[Taken], &Element, usize, usize) -> Option<(usize, usize)>)]
fn vacancy(taken: &[Taken], own: &Element, tall: usize, widest: usize) -> Option<(usize, usize)> {
    let fits = |one: &Taken| one.mode == own.mode && joins(one.role, own.role);
    if tall > 1 {
        return taken.windows(tall).enumerate().find_map(|(at, all)| {
            let lanes = all.iter().map(|one| one.lanes).max()?;
            (all.iter().all(fits) && lanes.saturating_add(widest) <= 4).then_some((at, lanes))
        });
    }
    let field = |lane: usize| (lane..lane.saturating_add(widest)).fold(0_u8, |mask, at| mask | 1_u8.wrapping_shl(short(at)));
    let hole = taken.iter().enumerate().filter(|(_, one)| fits(one)).find_map(|(at, one)| {
        (0..one.lanes).find(|&lane| one.holes & field(lane) == field(lane)).map(|lane| (at, lane))
    });
    hole.or_else(|| {
        taken
            .iter()
            .enumerate()
            .filter(|(_, one)| fits(one) && one.lanes.saturating_add(widest) <= 4)
            .min_by_key(|(at, one)| (one.lanes, *at))
            .map(|(at, one)| (at, one.lanes))
    })
}

/// 役目 `last` の行の後ろに、役目 `next` の行を置けるか。
///
/// # 契約
/// - 後: 役目 `last` の行の後ろに、役目 `next` の行を置けるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Element], bool) -> Vec<u8>)]
pub(super) fn section(rows: &[Element], output: bool) -> Vec<u8> {
    let mut sorted: Vec<&Element> = rows.iter().filter(|own| output || own.role.special().is_none()).collect();
    sorted.sort_by_key(|own| (own.register.map_or(u32::MAX, u32::from), own.first));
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
        words.extend([at, own.index, own.role.number(), own.component(), own.register.map_or(u32::MAX, u32::from), u32::from(mask) | (u32::from(used) << 8)]);
    }
    let mut made: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    made.extend(names);
    while made.len() & 3 != 0 {
        made.push(0xab);
    }
    made
}
