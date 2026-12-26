//! 関数の呼び出し、値を作る式、要素の選び出し、添え字。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::small;
use sake_shader::preprocess::Place;
use crate::kinds::{Class, Kind, Label, Scalar, Shape, Type};
use crate::scope::Symbol;
use crate::shapes::{self, Fit};
use crate::tree::{Expr, Function, Initial, Node};
use crate::usage::Word;
use crate::{Compiler, Maybe, table};

/// 引数を変える手間。小さいほど近い。
///
/// # 契約
/// - 後: 引数を変える手間。小さいほど近い @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Type, &Type) -> u32)]
fn distance(from: &Type, to: &Type) -> u32 {
    if from.kind == to.kind {
        return 0;
    }
    let (Some(own), Some(wanted)) = (from.as_number(), to.as_number()) else { return 1 };
    let mut cost = 0_u32;
    if own.scalar != wanted.scalar {
        cost = cost.saturating_add(if own.scalar.floating() == wanted.scalar.floating() { 1 } else { 2 });
    }
    if own.shape != wanted.shape {
        cost = cost.saturating_add(if own.shape.size() > wanted.shape.size() { 8 } else { 4 });
    }
    cost
}

/// 添え字に要る数の個数。添え字を持たない物なら無い。
///
/// # 契約
/// - 拒む: 添え字を持たない物なら `None`
/// - 後: 添え字に要る数の個数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Class) -> Option<u8>)]
const fn axes(class: Class) -> Option<u8> {
    Some(match class {
        Class::Buffer
        | Class::RwBuffer
        | Class::RovBuffer
        | Class::Structured
        | Class::RwStructured
        | Class::RovStructured
        | Class::Texture1
        | Class::RwTexture1
        | Class::RovTexture1
        | Class::InputPatch
        | Class::OutputPatch => 1,
        Class::Texture1Array
        | Class::RwTexture1Array
        | Class::RovTexture1Array
        | Class::Texture2
        | Class::RwTexture2
        | Class::RovTexture2
        | Class::Texture2Ms => 2,
        Class::Texture2Array
        | Class::RwTexture2Array
        | Class::RovTexture2Array
        | Class::Texture2MsArray
        | Class::Texture3
        | Class::RwTexture3
        | Class::RovTexture3 => 3,
        Class::Bytes
        | Class::Append
        | Class::Consume
        | Class::RwBytes
        | Class::RovBytes
        | Class::Cube
        | Class::CubeArray
        | Class::Texture
        | Class::Sampler
        | Class::Comparison
        | Class::Sampler1
        | Class::Sampler2
        | Class::Sampler3
        | Class::SamplerCube
        | Class::Points
        | Class::Lines
        | Class::Triangles
        | Class::Blend
        | Class::Depth
        | Class::Raster
        | Class::Vertex
        | Class::Pixel
        | Class::Geometry
        | Class::Hull
        | Class::Domain
        | Class::Compute
        | Class::Target
        | Class::DepthView
        | Class::StateBlock => return None,
    })
}

/// 並びの要素の名前。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 並びの要素の名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8], u8) -> Option<Vec<u8>>)]
fn swizzle(name: &[u8], count: u8) -> Option<Vec<u8>> {
    if name.is_empty() || name.len() > 4 {
        return None;
    }
    [b"xyzw", b"rgba"].iter().find_map(|set| {
        let found: Option<Vec<u8>> =
            name.iter().map(|byte| set.iter().position(|own| own == byte).and_then(|at| u8::try_from(at).ok())).collect();
        found.filter(|all| all.iter().all(|at| *at < count))
    })
}

/// 行列の要素の名前。`_m00` か `_11` の並び。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 行列の要素の名前。`_m00` か `_11` の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8], u8, u8) -> Option<Vec<u8>>)]
fn cells(name: &[u8], rows: u8, columns: u8) -> Option<Vec<u8>> {
    let zero = name.get(1) == Some(&b'm');
    let (width, first) = if zero { (4, b'0') } else { (3, b'1') };
    if name.is_empty() || !name.len().is_multiple_of(width) || name.len() > width.saturating_mul(4) {
        return None;
    }
    name.chunks(width)
        .map(|part| {
            let digits = match part {
                [b'_', b'm', row, column] if zero => (*row, *column),
                [b'_', row, column] => (*row, *column),
                _ => return None,
            };
            let (row, column) = (digits.0.checked_sub(first)?, digits.1.checked_sub(first)?);
            (row < rows && column < columns).then(|| row.saturating_mul(4).saturating_add(column))
        })
        .collect()
}

impl Compiler {
    /// `name(…)`
    ///
    /// # 契約
    /// - 後: 型の名前なら値を作る式、組み込み関数か書かれた関数ならその呼び出しの式。どれでもなければ誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], Vec<Maybe>, Place) -> Maybe)]
    pub(super) fn call(&mut self, name: &[u8], arguments: Vec<Maybe>, place: Place) -> Maybe {
        let near = self.nearby(name);
        if !near.is_empty() {
            return self.implicit_call(&near, arguments, place);
        }
        let functions = match self.lookup(name) {
            Some(Symbol::Function(all)) => all.clone(),
            Some(Symbol::Variable(_)) => {
                self.wrong(place, "X3005", &[b"'", name, b"': identifier represents a variable, not a function"]);
                return None;
            }
            Some(Symbol::Type(_) | Symbol::Member | Symbol::Other) | None => {
                if let Some(entry) = table::intrinsic(name) {
                    return self.intrinsic(entry, arguments, place);
                }
                self.wrong(place, "X3004", &[b"undeclared identifier '", name, b"'"]);
                return None;
            }
        };
        let count = arguments.len();
        let given: Option<Vec<Expr>> = arguments.into_iter().collect();
        let picked = given.as_ref().map(|given| self.nearest(&functions, given)).absent(Absent::Omitted, Ok(None));
        match (picked, given) {
            (Ok(Some(number)), Some(given)) => return self.invoke(number, name, given, place),
            (Ok(None), Some(given)) if let Some(entry) = table::intrinsic(name) => {
                return self.intrinsic(entry, given.into_iter().map(Some).collect(), place);
            }
            (Ok(_), _) => self.wrong(place, "X3013", &[b"'", name, format!("': no matching {count} parameter function").as_bytes()]),
            (Err(()), _) => self.wrong(place, "X3067", &[b"'", name, b"': ambiguous function call"]),
        }
        None
    }

    /// 引数 `given` に一番近い関数。同じ近さのものがあれば `Err`。
    ///
    /// # 契約
    /// - 拒む: 同じ近さのものがあれば `Err`
    /// - 後: 引数 `given` に一番近い関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[usize], &[Expr]) -> Result<Option<usize>, ()>)]
    pub(super) fn nearest(&self, functions: &[usize], given: &[Expr]) -> Result<Option<usize>, ()> {
        let mut best: Vec<(u32, usize)> = Vec::new();
        for number in functions {
            if let Some(cost) = self.program.functions.get(*number).and_then(|own| self.cost(own, given)) {
                best.push((cost, *number));
            }
        }
        if let ([], [only]) = (best.as_slice(), functions)
            && self.countable(*only, given.len())
        {
            return Ok(Some(*only));
        }
        let least = best.iter().map(|own| own.0).min();
        let mut close = best.iter().filter(|own| Some(own.0) == least);
        let found = close.next().map(|own| own.1);
        if close.next().is_some() { Err(()) } else { Ok(found) }
    }

    /// 関数 `number` が引数を `count` 個取れるか。
    ///
    /// # 契約
    /// - 後: 関数 `number` が引数を `count` 個取れるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, usize, usize) -> bool)]
    fn countable(&self, number: usize, count: usize) -> bool {
        self.program.functions.get(number).is_some_and(|own| {
            let fixed = own.parameters.iter().filter(|at| self.program.variables.get(**at).is_some_and(|one| one.initial.is_none())).count();
            fixed <= count && count <= own.parameters.len()
        })
    }

    /// 引数を関数 `own` に渡す手間。渡せなければ無い。
    ///
    /// # 契約
    /// - 拒む: 渡せなければ `None`
    /// - 後: 引数を関数 `own` に渡す手間 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Function, &[Expr]) -> Option<u32>)]
    fn cost(&self, own: &Function, given: &[Expr]) -> Option<u32> {
        let mut total = 0_u32;
        if given.len() > own.parameters.len() {
            return None;
        }
        for (index, number) in own.parameters.iter().enumerate() {
            let wanted = self.program.variables.get(*number)?;
            let Some(passed) = given.get(index) else {
                if wanted.initial.is_some() { continue }                return None
            };
            match shapes::convert(&passed.kind, &wanted.kind) {
                Fit::Fits { .. } => total = total.saturating_add(distance(&passed.kind, &wanted.kind)),
                Fit::Explicit | Fit::Never => return None,
            }
        }
        Some(total)
    }

    /// 関数 `number` を呼び出す式。
    ///
    /// # 契約
    /// - 後: 関数 `number` を呼び出す式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, usize, &[u8], Vec<Expr>, Place) -> Maybe)]
    pub(super) fn invoke(&mut self, number: usize, name: &[u8], given: Vec<Expr>, place: Place) -> Maybe {
        let function = self.program.functions.get(number)?;
        let (result, parameters) = (function.result.clone(), function.parameters.clone());
        let mut passed = Vec::new();
        let mut given = given.into_iter();
        for number in parameters {
            let wanted = self.program.variables.get(number)?.clone();
            let Some(own) = given.next() else {
                if let Some(Initial::One(value)) = wanted.initial.as_deref() {
                    passed.push(value.clone());
                }
                continue;
            };
            let kind = Type { constant: false, uniform: false, label: Label::Own, kind: wanted.kind.kind.clone() };
            passed.push(if wanted.usage.touches(Word::Out) {
                self.received(own, &kind, place, name)?
            } else {
                self.implicit(own, &kind, place, Some(name))?
            });
        }
        let kind = Type { constant: true, uniform: false, ..result };
        Some(Expr { node: Node::Call(number, passed), kind, place })
    }

    /// 型の名前で値を作る。
    ///
    /// # 契約
    /// - 後: 型の名前で値を作る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Type, Vec<Maybe>, Place) -> Maybe)]
    pub(super) fn construct(&mut self, kind: &Type, arguments: Vec<Maybe>, place: Place) -> Maybe {
        let given: Option<Vec<Expr>> = arguments.into_iter().collect();
        let Some(number) = kind.as_number() else {
            self.wrong(place, "X3037", &[b"constructors only defined for numeric base types"]);
            return None;
        };
        let given = given.absent_default(Absent::Omitted);
        let mut count = 0_u32;
        for own in &given {
            let Some(size) = Self::numbers(&own.kind) else {
                self.wrong(place, "X3017", &[b"cannot convert from 'object type' to 'numeric type'"]);
                return None;
            };
            count = count.saturating_add(size);
        }
        if count != u32::from(number.shape.size()) {
            self.wrong(place, "X3014", &[b"incorrect number of arguments to numeric-type constructor"]);
            return None;
        }
        let mut parts = Vec::new();
        for own in given {
            let shape = own.kind.as_number().map(|inner| inner.shape);
            parts.push(match shape {
                Some(shape) => self.implicit(own, &Type::number(number.scalar, shape), place, None)?,
                None => own,
            });
        }
        let constant = parts.iter().all(|part| part.written() || (part.kind.uniform && matches!(part.node, Node::Pick(..) | Node::Member(..))));
        let kind = Type { constant, uniform: false, label: Label::Own, kind: kind.kind.clone() };
        Some(Expr { node: Node::Build(parts), kind, place })
    }

    /// 型の持つ数の個数。物を含めば無い。
    ///
    /// # 契約
    /// - 拒む: 物を含めば `None`
    /// - 後: 型の持つ数の個数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Type) -> Option<u32>)]
    pub(super) fn numbers(kind: &Type) -> Option<u32> {
        match &kind.kind {
            Kind::Number(number) => Some(u32::from(number.shape.size())),
            Kind::Struct(shape) => shape.members().iter().try_fold(0_u32, |sum, own| Some(sum.saturating_add(Self::numbers(&own.kind)?))),
            Kind::Array(element, count) => Some(Self::numbers(element)?.saturating_mul(*count)),
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) => None,
        }
    }

    /// `own.name`
    ///
    /// # 契約
    /// - 後: 構造体の要素・並びの要素・行列の要素の並び・物の持つ値のどれかの式。無ければ誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Maybe, &[u8], Place) -> Maybe)]
    pub(super) fn subscript(&mut self, own: Maybe, name: &[u8], place: Place) -> Maybe {
        let own = own?;
        let found = match &own.kind.kind {
            Kind::Struct(shape) => shape.members().iter().rposition(|member| member.name == name).and_then(|at| {
                let kind = shape.members().get(at)?.kind.clone();
                let kind = Type { constant: kind.constant || own.kind.constant, uniform: own.kind.uniform, ..kind };
                Some((Node::Member(Box::new(own.clone()), at), kind))
            }),
            Kind::Number(number) => {
                let picked = match number.shape {
                    Shape::One => swizzle(name, 1),
                    Shape::Vector(count) => swizzle(name, count),
                    Shape::Matrix(rows, columns) => cells(name, rows, columns),
                };
                picked.map(|cells| {
                    let count = small(cells.len());
                    let shape = if count == 1 { Shape::One } else { Shape::Vector(count) };
                    let mut seen = cells.clone();
                    seen.sort_unstable();
                    seen.dedup();
                    let constant = own.kind.constant || (seen.len() != cells.len() && !own.kind.uniform);
                    let kind = Type { constant, uniform: own.kind.uniform && !own.kind.constant, ..Type::number(number.scalar, shape) };
                    (Node::Pick(Box::new(own.clone()), cells), kind)
                })
            }
            Kind::Object(object) if name == b"mips" && axes(object.class).is_some() => {
                Some((Node::Mips(Box::new(own.clone())), own.kind.clone()))
            }
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Array(..) => None,
        };
        let Some((node, kind)) = found else {
            self.wrong(place, "X3018", &[b"invalid subscript '", name, b"'"]);
            return None;
        };
        Some(Expr { node, kind, place })
    }

    /// `own[index]`
    ///
    /// # 契約
    /// - 後: 並び・ベクトル・行列・物の要素の式。添え字を付けられなければ誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Maybe, Maybe, Place) -> Maybe)]
    pub(super) fn index(&mut self, own: Maybe, index: Maybe, place: Place) -> Maybe {
        let (own, index) = (own?, index?);
        let marks = |kind: Type| Type { constant: kind.constant || own.kind.constant, uniform: own.kind.uniform && !own.kind.constant, ..kind };
        let (kind, wanted) = match &own.kind.kind {
            Kind::Array(element, _) => (marks((**element).clone()), 1),
            Kind::Number(number) => match number.shape {
                Shape::One => return self.unindexed(place),
                Shape::Vector(_) => (marks(Type::number(number.scalar, Shape::One)), 1),
                Shape::Matrix(_, columns) => (marks(Type::number(number.scalar, Shape::Vector(columns))), 1),
            },
            Kind::Object(object) => {
                let Some(count) = axes(object.class) else { return self.unindexed(place) };
                if matches!(own.node, Node::Mips(_)) {
                    let level = self.implicit(index, &Type::number(Scalar::Uint, Shape::One), place, None)?;
                    let kind = own.kind.clone();
                    return Some(Expr { node: Node::Level(Box::new(own), Box::new(level)), kind, place });
                }
                let element = object.element.clone().absent_with(Absent::Omitted, || Type::number(Scalar::Float, Shape::Vector(4)));
                let kind = Type { constant: !object.class.writable(), uniform: false, ..element };
                (kind, count)
            }
            Kind::Void | Kind::Null | Kind::Text | Kind::Struct(_) => return self.unindexed(place),
        };
        let shape = index.kind.as_number().map(|number| number.shape);
        let numeric = own.kind.as_object().is_none();
        if !shape.is_some_and(|shape| shape.size() == wanted || (numeric && shapes::single(shape))) {
            let text = b"invalid type for index - index must be a scalar, or a vector with the correct number of dimensions";
            self.wrong(place, "X3120", &[text]);
            return None;
        }
        let scalar = match index.kind.as_number().map(|number| number.scalar) {
            Some(own) if !own.floating() && own != Scalar::Bool => own,
            _ => Scalar::Uint,
        };
        let index = Self::shaped(index, scalar, if wanted == 1 { Shape::One } else { Shape::Vector(wanted) });
        Some(Expr { node: Node::Index(Box::new(own), Box::new(index)), kind, place })
    }

    /// 添え字を付けられないと書く。
    ///
    /// # 契約
    /// - 後: 添え字を付けられないと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Place) -> Maybe)]
    fn unindexed(&mut self, place: Place) -> Maybe {
        self.wrong(place, "X3121", &[b"array, matrix, vector, or indexable object type expected in index expression"]);
        None
    }
}
