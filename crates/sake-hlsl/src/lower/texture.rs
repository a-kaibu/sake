//! テクスチャとバッファーを読む命令。

use sake_num::{OrAbsent as _, Absent};

use crate::Refusal;
use sake_shader::preprocess::Place;
use crate::kinds::Class;
use crate::tree::{Expr, Node};
use crate::lower::code::{Base, Cell, Fetch, Op};
use crate::lower::convert::{Sort, sort_of};
use crate::lower::layout;
use crate::lower::{Lower, Stuck};

/// 種類 `class` の、位置を表す成分の数 (並びの番号を含む)。読む物でなければ無い。
///
/// # 契約
/// - 拒む: 読む物でなければ `None`
/// - 後: 種類 `class` の、位置を表す成分の数 (並びの番号を含む) @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Class) -> Option<usize>)]
pub(super) const fn coordinates(class: Class) -> Option<usize> {
    Some(match class {
        Class::Buffer | Class::Texture1 => 1,
        Class::Texture1Array | Class::Texture2 | Class::Texture2Ms => 2,
        Class::Texture2Array | Class::Texture2MsArray | Class::Texture3 | Class::Cube => 3,
        Class::CubeArray => 4,
        Class::Bytes | Class::Structured | Class::Append | Class::Consume | Class::RwBuffer | Class::RwBytes | Class::RwStructured | Class::RwTexture1 | Class::RwTexture1Array | Class::RwTexture2 | Class::RwTexture2Array | Class::RwTexture3 | Class::RovBuffer | Class::RovBytes | Class::RovStructured | Class::RovTexture1 | Class::RovTexture1Array | Class::RovTexture2 | Class::RovTexture2Array | Class::RovTexture3 | Class::Texture | Class::Sampler | Class::Comparison | Class::Sampler1 | Class::Sampler2 | Class::Sampler3 | Class::SamplerCube | Class::InputPatch | Class::OutputPatch | Class::Points | Class::Lines | Class::Triangles | Class::Blend | Class::Depth | Class::Raster | Class::Vertex | Class::Pixel | Class::Geometry | Class::Hull | Class::Domain | Class::Compute | Class::Target | Class::DepthView | Class::StateBlock => return None,
    })
}

/// 種類 `class` の、大きさの問い合わせで答える成分の数。
///
/// # 契約
/// - 後: 種類 `class` の、大きさの問い合わせで答える成分の数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Class) -> usize)]
const fn sizes(class: Class) -> usize {
    match class {
        Class::Buffer | Class::Texture1 => 1,
        Class::Texture1Array | Class::Texture2 | Class::Texture2Ms | Class::Cube => 2,
        Class::Bytes | Class::Structured | Class::Append | Class::Consume | Class::RwBuffer | Class::RwBytes | Class::RwStructured | Class::Texture2Array | Class::Texture2MsArray | Class::Texture3 | Class::CubeArray | Class::RwTexture1 | Class::RwTexture1Array | Class::RwTexture2 | Class::RwTexture2Array | Class::RwTexture3 | Class::RovBuffer | Class::RovBytes | Class::RovStructured | Class::RovTexture1 | Class::RovTexture1Array | Class::RovTexture2 | Class::RovTexture2Array | Class::RovTexture3 | Class::Texture | Class::Sampler | Class::Comparison | Class::Sampler1 | Class::Sampler2 | Class::Sampler3 | Class::SamplerCube | Class::InputPatch | Class::OutputPatch | Class::Points | Class::Lines | Class::Triangles | Class::Blend | Class::Depth | Class::Raster | Class::Vertex | Class::Pixel | Class::Geometry | Class::Hull | Class::Domain | Class::Compute | Class::Target | Class::DepthView | Class::StateBlock => 3,
    }
}

/// 物を指す値の、変数の番号と並びの中の番号。
///
/// # 契約
/// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
/// - 後: 物を指す値の、変数の番号と並びの中の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> Result<(usize, u32), Stuck>)]
fn thing(cells: &[Cell]) -> Result<(usize, u32), Stuck> {
    match cells.first().map(|cell| cell.base) {
        Some(Base::Thing(number, at)) => Ok((number, at)),
        _ => Err(Stuck::Refused(Refusal::ResourceValue)),
    }
}

impl Lower<'_> {
    /// 物 `own` のメソッド `name`。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 物 `own` のメソッド `name` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &str, &[Expr], &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn method(&mut self, own: &Expr, name: &'static str, all: &[Expr], expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let class = own.kind.as_object().map(|object| object.class).ok_or(Stuck::Wrong)?;
        if coordinates(class).is_none() {
            return Err(Stuck::Refused(Refusal::TextureMethod));
        }
        let resource = thing(&self.eval(own)?)?;
        match name {
            "GetDimensions" => self.dimensions(class, resource, all),
            "Load" => self.loaded(class, resource, all, expr),
            "GetSamplePosition" => {
                let at = self.eval(all.first().ok_or(Stuck::Wrong)?)?;
                let made = self.build.fetch(Op::SAMPLE_POS, 4, &[&at], Fetch { resource: Some(resource), ..Fetch::default() });
                Ok(made.into_iter().take(2).collect())
            }
            _ => self.sampled(resource, name, all, expr),
        }
    }

    /// 命令に書けるずらし。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 命令に書けるずらし @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&[Cell]) -> Option<[i8; 3]>)]
    fn shift(cells: &[Cell]) -> Option<[i8; 3]> {
        let mut made = [0; 3];
        for (slot, cell) in made.iter_mut().zip(cells) {
            *slot = i8::try_from(cell.as_word()?.cast_signed()).ok().filter(|value| (-8..8).contains(value))?;
        }
        Some(made)
    }

    /// 命令に書くしかないずらし。書けない時の誤りを `count` 個書く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 命令に書くしかないずらし。書けない時の誤りを `count` 個書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, usize, Place) -> Result<[i8; 3], Stuck>)]
    fn fixed(&mut self, own: &Expr, count: usize, place: Place) -> Result<[i8; 3], Stuck> {
        let cells = self.eval(own)?;
        Self::shift(&cells).ok_or_else(|| {
            for _ in 0..count {
                let text = "offset texture instructions must take offset which can resolve to integer literal in the range -8 to 7";
                self.wrong(place, "X4566", text.to_owned());
            }
            Stuck::Wrong
        })
    }

    /// 点ごとに違うずらしで 4 回集める。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 点ごとに違うずらしで 4 回集める @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]], &[Expr], &Fetch) -> Result<Vec<Cell>, Stuck>)]
    fn spread(&mut self, op: Op, sources: &[&[Cell]], rest: &[Expr], fetch: &Fetch) -> Result<Vec<Cell>, Stuck> {
        let mut made = Vec::new();
        let mut known: Vec<(Vec<Cell>, Vec<Cell>)> = Vec::new();
        for (at, own) in rest.iter().enumerate() {
            let cells = self.eval(own)?;
            let all = if let Some((_, all)) = known.iter().find(|one| one.0 == cells) {
                all.clone()
            } else {
                let all = self.gather(op, sources, &cells, fetch.clone());
                known.push((cells, all.clone()));
                all
            };
            made.extend(all.get(at).copied());
        }
        Ok(made)
    }

    /// ずらし `offset` で集める。命令に書けなければレジスタから読む。
    ///
    /// # 契約
    /// - 後: ずらし `offset` で集める。命令に書けなければレジスタから読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]], &[Cell], Fetch) -> Vec<Cell>)]
    fn gather(&mut self, op: Op, sources: &[&[Cell]], offset: &[Cell], fetch: Fetch) -> Vec<Cell> {
        if let Some(offset) = Self::shift(offset) {
            return self.build.fetch(op, 4, sources, Fetch { offset, ..fetch });
        }
        let op = if op == Op::GATHER { Op::GATHER_PO } else { Op::GATHER_PO_C };
        let all: Vec<&[Cell]> = sources.iter().take(1).copied().chain([offset]).chain(sources.iter().skip(1).copied()).collect();
        self.build.fetch(op, 4, &all, fetch)
    }

    /// 標本を取るメソッド。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 標本を取るメソッド @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, (usize, u32), &str, &[Expr], &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn sampled(&mut self, resource: (usize, u32), name: &'static str, all: &[Expr], expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let (op, fixed) = match name {
            "Sample" => (Op::SAMPLE, 2),
            "SampleBias" => (Op::SAMPLE_B, 3),
            "SampleLevel" => (Op::SAMPLE_L, 3),
            "SampleGrad" => (Op::SAMPLE_D, 4),
            "SampleCmp" => (Op::SAMPLE_C, 3),
            "SampleCmpLevelZero" => (Op::SAMPLE_C_LZ, 3),
            "CalculateLevelOfDetail" | "CalculateLevelOfDetailUnclamped" => (Op::LOD, 2),
            "Gather" | "GatherRed" | "GatherGreen" | "GatherBlue" | "GatherAlpha" => (Op::GATHER, 2),
            "GatherCmp" | "GatherCmpRed" | "GatherCmpGreen" | "GatherCmpBlue" | "GatherCmpAlpha" => (Op::GATHER_C, 3),
            _ => return Err(Stuck::Refused(Refusal::TextureMethod)),
        };
        let supported = match op {
            Op::LOD | Op::GATHER => self.target.major >= 5 || self.target.minor >= 1,
            Op::GATHER_C => self.target.major >= 5,
            _ => true,
        };
        if !supported || (op == Op::GATHER && self.target.major < 5 && !matches!(name, "Gather" | "GatherRed")) {
            return Ok(self.unmapped(expr));
        }
        let (given, rest) = all.split_at_checked(fixed).ok_or(Stuck::Wrong)?;
        let (sampler, values) = given.split_first().ok_or(Stuck::Wrong)?;
        let sampler = thing(&self.eval(sampler)?)?;
        if matches!(op, Op::SAMPLE | Op::SAMPLE_B | Op::SAMPLE_C | Op::LOD) {
            self.slopes.push(expr.place);
        }
        let mut sources = Vec::new();
        for own in values {
            sources.push(self.read(own)?);
        }
        let channel = match name {
            "GatherGreen" | "GatherCmpGreen" => 1,
            "GatherBlue" | "GatherCmpBlue" => 2,
            "GatherAlpha" | "GatherCmpAlpha" => 3,
            _ => 0,
        };
        let width = match op {
            Op::SAMPLE_C | Op::SAMPLE_C_LZ => 1,
            Op::LOD => 2,
            _ => 4,
        };
        let sources: Vec<&[Cell]> = sources.iter().map(Vec::as_slice).collect();
        let fetch = Fetch { resource: Some(resource), sampler: Some(sampler), channel, ..Fetch::default() };
        let offset = match rest {
            [] => [0; 3],
            [own] if sort_of(&own.kind) == Sort::Int => {
                if op.gathers() && self.target.major >= 5 {
                    let offset = self.eval(own)?;
                    return Ok(self.gather(op, &sources, &offset, fetch));
                }
                self.fixed(own, 1, expr.place)?
            }
            [_, _, _, _] if op.gathers() => return self.spread(op, &sources, rest, &fetch),
            _ => return Err(Stuck::Refused(Refusal::TextureStatus)),
        };
        let fetch = Fetch { offset, ..fetch };
        let made = self.build.fetch(op, width, &sources, fetch);
        let first = usize::from(name == "CalculateLevelOfDetailUnclamped");
        Ok(made.into_iter().skip(first).take(layout::count(&expr.kind)).collect())
    }

    /// 番号の位置を、4 個の成分にする。
    ///
    /// # 契約
    /// - 後: 番号の位置を、4 個の成分にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&[Cell]) -> Vec<Cell>)]
    fn addressed(cells: &[Cell]) -> Vec<Cell> {
        let last = cells.last().copied().absent(Absent::Empty, Cell::new(Base::Lost));
        cells.iter().copied().chain(core::iter::repeat(last)).take(4).collect()
    }

    /// `Load`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 画素の番号で読む命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Class, (usize, u32), &[Expr], &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn loaded(&mut self, class: Class, resource: (usize, u32), all: &[Expr], expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let (place, rest) = all.split_first().ok_or(Stuck::Wrong)?;
        let mut at = self.read(place)?;
        let many = matches!(class, Class::Texture2Ms | Class::Texture2MsArray);
        let (index, rest) = match (many, rest.split_first()) {
            (true, Some((own, rest))) => (Some(self.eval(own)?), rest),
            (_, _) => (None, rest),
        };
        let offset = match rest {
            [] => [0; 3],
            [own] if sort_of(&own.kind) == Sort::Int => self.fixed(own, 2, expr.place)?,
            _ => return Err(Stuck::Refused(Refusal::TextureStatus)),
        };
        if many {
            at.push(Cell::word(0));
        }
        let fetch = Fetch { offset, resource: Some(resource), ..Fetch::default() };
        Ok(self.texel(&at, index, fetch, expr))
    }

    /// 位置 `at` の要素を読む。
    ///
    /// # 契約
    /// - 後: 位置 `at` の要素を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], Option<Vec<Cell>>, Fetch, &Expr) -> Vec<Cell>)]
    fn texel(&mut self, at: &[Cell], index: Option<Vec<Cell>>, fetch: Fetch, expr: &Expr) -> Vec<Cell> {
        let at = Self::addressed(at);
        let made = match index {
            Some(index) => self.build.fetch(Op::LDMS, 4, &[&at, &index], fetch),
            None => self.build.fetch(Op::LD, 4, &[&at], fetch),
        };
        made.into_iter().take(layout::count(&expr.kind)).collect()
    }

    /// 物の添え字。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 物の添え字 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &Expr, &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn element(&mut self, expr: &Expr, own: &Expr, at: &Expr) -> Result<Vec<Cell>, Stuck> {
        let (own, level) = match &own.node {
            Node::Level(own, level) => (&**own, Cell::at(&self.eval(level)?, 0)),
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => (own, Cell::word(0)),
        };
        let class = own.kind.as_object().map(|object| object.class).ok_or(Stuck::Wrong)?;
        if coordinates(class).is_none() {
            return Err(Stuck::Refused(Refusal::ResourceValue));
        }
        let resource = thing(&self.eval(own)?)?;
        let outer = core::mem::replace(&mut self.current, expr.place);
        let mut cells = self.read(at)?;
        self.current = outer;
        if class != Class::Buffer {
            cells.push(level);
        }
        let many = matches!(class, Class::Texture2Ms | Class::Texture2MsArray);
        Ok(self.texel(&cells, many.then(|| vec![Cell::word(0)]), Fetch { resource: Some(resource), ..Fetch::default() }, expr))
    }

    /// 書き先 `target` は、書ける物の要素か。
    ///
    /// # 契約
    /// - 後: 要素や成分を選ぶ前の値が物なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Expr) -> bool)]
    pub(super) fn written(target: &Expr) -> bool {
        match &target.node {
            Node::Pick(own, _) | Node::Member(own, _) | Node::Index(own, _) => own.kind.as_object().is_some() || Self::written(own),
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Mips(_) | Node::Level(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => false,
        }
    }

    /// `GetDimensions`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 大きさを答える命令の値を、引数の変数へ書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Class, (usize, u32), &[Expr]) -> Result<Vec<Cell>, Stuck>)]
    fn dimensions(&mut self, class: Class, resource: (usize, u32), all: &[Expr]) -> Result<Vec<Cell>, Stuck> {
        let count = sizes(class);
        let fetch = |whole: bool| Fetch { resource: Some(resource), whole, ..Fetch::default() };
        if class == Class::Buffer {
            let made = self.build.fetch(Op::BUFINFO, 1, &[], fetch(true));
            let own = all.first().ok_or(Stuck::Wrong)?;
            let made = self.cast(&made, Sort::Uint, sort_of(&own.kind));
            self.assign(own, &made)?;
            return Ok(Vec::new());
        }
        let many = matches!(class, Class::Texture2Ms | Class::Texture2MsArray);
        let (level, outs) = if all.len() > count && !many {
            let (first, outs) = all.split_first().ok_or(Stuck::Wrong)?;
            (self.eval(first)?, outs)
        } else {
            (vec![Cell::word(0)], all)
        };
        let whole = outs.first().is_some_and(|own| sort_of(&own.kind) != Sort::Real);
        let made = self.build.fetch(Op::RESINFO, 4, &[&level], fetch(whole));
        for (at, own) in outs.iter().enumerate() {
            let cell = if at < count {
                made.get(at).copied()
            } else if many {
                self.build.fetch(Op::SAMPLE_INFO, 1, &[], fetch(whole)).first().copied()
            } else {
                made.get(3).copied()
            };
            self.assign(own, &[cell.absent(Absent::PastEnd, Cell::new(Base::Lost))])?;
        }
        Ok(Vec::new())
    }
}
