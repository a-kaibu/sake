//! 宣言の頭: 指定の語と型。

use std::rc::Rc;

use sake_shader::preprocess::{Kind as Lexeme, Place};
use crate::kinds::{Class, Kind, Label, Major, Norm, Number, Object, Scalar, Shape, Type};
use crate::reader::{Halt, span};
use crate::scope::Symbol;
use crate::usage::{Spot, Usage, Word};
use crate::{Compiler, words};

/// 型の並びの長さの限り。
const LONGEST: i64 = 65536;

/// 名前の後ろまで読んだ型。
#[derive(Clone, Debug)]
pub(super) struct Shaped {
    /// 型。
    pub(super) kind: Type,
    /// 長さに誤りが無い。
    pub(super) sound: bool,
    /// 名前の次の字句の位置。
    pub(super) open: Place,
}

/// 物の要素の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Element {
    /// 書かない。
    None,
    /// 書かなくてもよい。書かなければ float4。
    Optional,
    /// 書く。
    Required,
}

/// 種類 `class` の物の、要素の書き方。
///
/// # 契約
/// - 後: 種類 `class` の物の、要素の書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Class) -> Element)]
const fn element(class: Class) -> Element {
    match class {
        Class::Buffer
        | Class::Texture1
        | Class::Texture1Array
        | Class::Texture2
        | Class::Texture2Array
        | Class::Texture3
        | Class::Cube
        | Class::CubeArray => Element::Optional,
        Class::Structured
        | Class::Append
        | Class::Consume
        | Class::RwBuffer
        | Class::RwStructured
        | Class::Texture2Ms
        | Class::Texture2MsArray
        | Class::RwTexture1
        | Class::RwTexture1Array
        | Class::RwTexture2
        | Class::RwTexture2Array
        | Class::RwTexture3
        | Class::RovBuffer
        | Class::RovStructured
        | Class::RovTexture1
        | Class::RovTexture1Array
        | Class::RovTexture2
        | Class::RovTexture2Array
        | Class::RovTexture3
        | Class::InputPatch
        | Class::OutputPatch
        | Class::Points
        | Class::Lines
        | Class::Triangles => Element::Required,
        Class::Bytes
        | Class::RwBytes
        | Class::RovBytes
        | Class::Texture
        | Class::Sampler
        | Class::Comparison
        | Class::Sampler1
        | Class::Sampler2
        | Class::Sampler3
        | Class::SamplerCube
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
        | Class::StateBlock => Element::None,
    }
}

impl Compiler {
    /// `at` 個先の字句から型の名前が始まるか。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `at` 個先の字句から型の名前が始まるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<bool, Halt>)]
    pub(super) fn type_ahead(&mut self, at: usize) -> Result<bool, Halt> {
        let token = self.read.glance(at)?;
        if token.kind != Lexeme::Word {
            return Ok(false);
        }
        let name = self.read.text(&token).to_vec();
        Ok(self.type_word(&name))
    }

    /// 語 `name` が型の名前の頭になるか。
    ///
    /// # 契約
    /// - 後: 語 `name` が型の名前の頭になるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> bool)]
    pub(super) fn type_word(&self, name: &[u8]) -> bool {
        matches!(name, b"void" | b"string" | b"vector" | b"matrix" | b"struct" | b"class" | b"interface" | b"unsigned" | b"snorm" | b"unorm")
            || matches!(name, b"row_major" | b"column_major" | b"const")
            || words::object(name).is_some()
            || match self.lookup(name) {
                Some(Symbol::Type(_)) => true,
                Some(Symbol::Variable(_) | Symbol::Function(_) | Symbol::Member | Symbol::Other) => false,
                None => words::number(name).is_some() || words::builtin(name).is_some(),
            }
    }

    /// 式の頭にある型の後ろが `(` か。型の引数 `< >` は飛ばす。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 式の頭にある型の後ろが `(` か。型の引数 `< >` は飛ばす @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<bool, Halt>)]
    pub(super) fn maker_ahead(&mut self, from: usize) -> Result<bool, Halt> {
        let mut at = from.saturating_add(1);
        let next = self.read.glance(at)?;
        if self.read.text(&next) == b"<" {
            loop {
                let token = self.read.glance(at)?;
                at = at.saturating_add(1);
                if token.kind == Lexeme::End || self.read.text(&token) == b">" {
                    break;
                }
            }
        }
        let after = self.read.glance(at)?;
        Ok(after.kind == Lexeme::Mark && self.read.text(&after) == b"(")
    }

    /// 場所 `spot` の宣言の頭を読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 場所 `spot` の宣言の頭を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Spot) -> Result<(Usage, Type), Halt>)]
    pub(super) fn specifier(&mut self, spot: Spot) -> Result<(Usage, Type), Halt> {
        let start = self.read.glance(0)?.place;
        let mut usage = Usage::default();
        loop {
            let token = self.read.glance(0)?;
            let Some(word) = Word::of(self.read.text(&token)).filter(|word| word.allowed(spot)) else { break };
            self.read.read_on()?;
            if usage.touches(word) && (word == Word::Both || usage.has(word)) {
                self.wrong(span(start, token.place), "X3048", &[b"duplicate usages specified"]);
            }
            usage = usage.with(word);
            self.exclusive(usage, span(start, token.place));
        }
        let (mut kind, _) = self.type_name()?;
        let place = span(start, self.read.last);
        if usage.touches(Word::Row) || usage.touches(Word::Column) {
            let major = if usage.touches(Word::Row) { Major::Row } else { Major::Column };
            match kind.as_number() {
                Some(number) if matches!(number.shape, Shape::Matrix(..)) => kind.kind = Kind::Number(Number { major, ..number }),
                Some(_) | None => self.wrong(place, "X3077", &[b"non-matrix types cannot be declared 'row_major' or 'column_major'"]),
            }
        }
        if usage.touches(Word::Const) {
            kind.constant = true;
        }
        Ok((usage, kind))
    }

    /// 一緒に書けない語を確かめる。
    ///
    /// # 契約
    /// - 後: 一緒に書けない語を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Usage, Place) -> ())]
    fn exclusive(&mut self, usage: Usage, place: Place) {
        if usage.touches(Word::Row) && usage.touches(Word::Column) {
            self.wrong(place, "X3048", &[b"matrix types cannot be both column_major and row_major"]);
        }
        if usage.touches(Word::Flat) && [Word::Linear, Word::Screen, Word::Centroid].into_iter().any(|word| usage.touches(word)) {
            self.wrong(place, "X3048", &[b"constinterp usage cannot be used with linear, noperspective, or centroid usage"]);
        }
    }

    /// 型の名前を読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 型の名前を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(Type, Place), Halt>)]
    pub(super) fn type_name(&mut self) -> Result<(Type, Place), Halt> {
        let token = self.read.glance(0)?;
        if token.kind != Lexeme::Word {
            return Err(self.unexpected());
        }
        let name = self.read.text(&token).to_vec();
        let kind = match name.as_slice() {
            b"unsigned" | b"snorm" | b"unorm" => self.signed(&name)?,
            b"struct" | b"class" | b"interface" => self.structure()?,
            b"void" => {
                self.read.read_on()?;
                Kind::Void.into()
            }
            b"string" => {
                self.read.read_on()?;
                Kind::Text.into()
            }
            b"vector" => self.vector()?,
            b"matrix" => self.matrix()?,
            _ => self.named(&name)?,
        };
        Ok((kind, span(token.place, self.read.last)))
    }

    /// 名前で書かれた型。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 名前で書かれた型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<Type, Halt>)]
    fn named(&mut self, name: &[u8]) -> Result<Type, Halt> {
        if let Some(class) = words::object(name) {
            return self.object(class);
        }
        if words::reserved(name) {
            return Err(self.unexpected());
        }
        let token = self.read.glance(0)?;
        match self.lookup(name) {
            Some(Symbol::Type(kind)) => {
                let kind = kind.clone();
                self.read.read_on()?;
                Ok(kind)
            }
            Some(Symbol::Variable(_) | Symbol::Function(_) | Symbol::Member | Symbol::Other) => {
                self.unrecognized(&token);
                Err(Halt::End)
            }
            None => {
                let Some(kind) = words::number(name).or_else(|| words::builtin(name)) else {
                    self.unrecognized(&token);
                    return Err(Halt::End);
                };
                self.read.read_on()?;
                Ok(kind)
            }
        }
    }

    /// 数の頭の `unsigned` `snorm` `unorm`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 数の頭の `unsigned` `snorm` `unorm` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<Type, Halt>)]
    fn signed(&mut self, word: &[u8]) -> Result<Type, Halt> {
        let start = self.read.read_on()?.place;
        let token = self.read.glance(0)?;
        let text = self.read.text(&token).to_vec();
        if token.kind != Lexeme::Word || matches!(text.as_slice(), b"unsigned" | b"snorm" | b"unorm")
            || !self.type_word(&text)
            || words::object(&text).is_some()
            || matches!(text.as_slice(), b"string" | b"void" | b"struct" | b"class" | b"interface")
        {
            return Err(self.unexpected());
        }
        let (kind, _) = self.type_name()?;
        let number = kind.as_number();
        let changed = match (word, number) {
            (b"unsigned", Some(number)) if number.scalar == Scalar::Int => Some(Number { scalar: Scalar::Uint, ..number }),
            (b"snorm", Some(number)) if number.scalar.floating() => Some(Number { norm: Norm::Signed, ..number }),
            (b"unorm", Some(number)) if number.scalar.floating() => Some(Number { norm: Norm::Unsigned, ..number }),
            (_, _) => None,
        };
        let Some(changed) = changed else {
            self.wrong(span(start, self.read.last), "X3085", &[word, b" can not be used with type"]);
            return Ok(kind);
        };
        Ok(Kind::Number(changed).into())
    }

    /// 型の引数に書かれた整数。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 型の引数に書かれた整数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<i64>, Halt>)]
    fn argument(&mut self) -> Result<Option<i64>, Halt> {
        let expr = self.binary(super::expression::Start::Tight, crate::expression::SUM)?;
        Ok(expr.and_then(|expr| self.constant(&expr)))
    }

    /// `vector`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `<型, 数>` を省けば小数 4 個の、書かれた型と数のベクトル @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Type, Halt>)]
    fn vector(&mut self) -> Result<Type, Halt> {
        let Some((inner, counts, place)) = self.generic(1)? else { return Ok(Type::number(Scalar::Float, Shape::Vector(4))) };
        let count = counts.first().copied().flatten();
        Ok(self.sized(inner, count.map(Shape::Vector), place, [("X3122", b"vector element type must be a scalar type"), ("X3052", b"vector dimension must be between 1 and 4")]))
    }

    /// `matrix`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `<型, 行, 列>` を省けば小数 4 行 4 列の、書かれた型と大きさの行列 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self) -> Result<Type, Halt>)]
    fn matrix(&mut self) -> Result<Type, Halt> {
        let Some((inner, counts, place)) = self.generic(2)? else { return Ok(Type::number(Scalar::Float, Shape::Matrix(4, 4))) };
        let shape = if let [Some(rows), Some(columns)] = *counts { Some(Shape::Matrix(rows, columns)) } else { None };
        Ok(self.sized(inner, shape, place, [("X3123", b"matrix element type must be a scalar type"), ("X3053", b"matrix dimensions must be between 1 and 4")]))
    }

    /// `<型, 数, …>` を読む。答えは、型と、`count` 個の数と、全体の位置。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`。`<` が続かなければ `Ok(None)`
    /// - 後: 1 から 4 でない数は無い。`<` が続かなければ、答えは無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Option<(Type, Vec<Option<u8>>, Place)>, Halt>)]
    fn generic(&mut self, count: usize) -> Result<Option<(Type, Vec<Option<u8>>, Place)>, Halt> {
        let start = self.read.read_on()?.place;
        if !self.read.eat(b"<")? {
            return Ok(None);
        }
        let (inner, _) = self.type_name()?;
        let mut counts = Vec::new();
        for _ in 0..count {
            self.expect(b",")?;
            let written = self.argument()?;
            counts.push(written.and_then(|written| u8::try_from(written).ok()).filter(|written| (1..=4).contains(written)));
        }
        self.expect(b">")?;
        Ok(Some((inner, counts, span(start, self.read.last))))
    }

    /// 数の型 `inner` を `shape` に並べた型。`wrong` は、数でない時と、大きさが範囲に無い時の誤り。
    ///
    /// # 契約
    /// - 後: 作れなければ誤りを書いて `inner` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Type, Option<Shape>, Place, [(&str, &[u8]); 2]) -> Type)]
    fn sized(&mut self, inner: Type, shape: Option<Shape>, place: Place, wrong: [(&str, &[u8]); 2]) -> Type {
        let [scalar, size] = wrong;
        let own = inner.as_number().filter(|own| own.shape == Shape::One);
        let (code, text) = match (own, shape) {
            (Some(own), Some(shape)) => return Type { label: Label::Generic, ..Kind::Number(Number { shape, ..own }).into() },
            (Some(_), None) => size,
            (None, _) => scalar,
        };
        self.wrong(place, code, &[text]);
        inner
    }

    /// 物の型。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 要素の型と標本の数を読んだ、物の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Class) -> Result<Type, Halt>)]
    fn object(&mut self, class: Class) -> Result<Type, Halt> {
        let start = self.read.read_on()?.place;
        let wanted = element(class);
        let angled = match wanted {
            Element::None => false,
            Element::Optional => self.read.eat(b"<")?,
            Element::Required => {
                self.expect(b"<")?;
                true
            }
        };
        if !angled {
            let inner = match class {
                Class::Bytes | Class::RwBytes | Class::RovBytes => Some(Type::number(Scalar::Uint, Shape::One)),
                _ if wanted == Element::Optional => Some(Type::number(Scalar::Float, Shape::Vector(4))),
                Class::Buffer | Class::Structured | Class::Append | Class::Consume | Class::RwBuffer | Class::RwStructured | Class::Texture1 | Class::Texture1Array | Class::Texture2 | Class::Texture2Array | Class::Texture2Ms | Class::Texture2MsArray | Class::Texture3 | Class::Cube | Class::CubeArray | Class::RwTexture1 | Class::RwTexture1Array | Class::RwTexture2 | Class::RwTexture2Array | Class::RwTexture3 | Class::RovBuffer | Class::RovStructured | Class::RovTexture1 | Class::RovTexture1Array | Class::RovTexture2 | Class::RovTexture2Array | Class::RovTexture3 | Class::Texture | Class::Sampler | Class::Comparison | Class::Sampler1 | Class::Sampler2 | Class::Sampler3 | Class::SamplerCube | Class::InputPatch | Class::OutputPatch | Class::Points | Class::Lines | Class::Triangles | Class::Blend | Class::Depth | Class::Raster | Class::Vertex | Class::Pixel | Class::Geometry | Class::Hull | Class::Domain | Class::Compute | Class::Target | Class::DepthView | Class::StateBlock => None,
            };
            return Ok(Kind::Object(Rc::new(Object { class, element: inner, count: None })).into());
        }
        if !self.type_ahead(0)? {
            return Err(self.unexpected());
        }
        let (inner, _) = self.type_name()?;
        let patch = matches!(class, Class::InputPatch | Class::OutputPatch);
        let counted = patch || matches!(class, Class::Texture2Ms | Class::Texture2MsArray);
        let mut count = None;
        if patch || (counted && self.read.at(b",")?) {
            self.expect(b",")?;
            count = self.argument()?;
        }
        self.expect(b">")?;
        let place = span(start, self.read.last);
        if count == Some(0) {
            let text: &[u8] = if patch { b"vertex count must be non-zero" } else { b"sample count must be non-zero" };
            self.wrong(place, "X3020", &[text]);
        }
        self.element(class, &inner, place);
        let count = count.and_then(|count| u32::try_from(count).ok());
        Ok(Kind::Object(Rc::new(Object { class, element: Some(inner), count })).into())
    }

    /// 物の要素の型を確かめる。
    ///
    /// # 契約
    /// - 後: 物の要素の型を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Class, &Type, Place) -> ())]
    fn element(&mut self, class: Class, inner: &Type, place: Place) {
        if inner.as_object().is_some() || matches!(inner.kind, Kind::Text) {
            self.wrong(place, "X3124", &[b"object element type cannot be an object type"]);
            return;
        }
        let typed = !matches!(
            class,
            Class::Structured
                | Class::Append
                | Class::Consume
                | Class::RwStructured
                | Class::RovStructured
                | Class::InputPatch
                | Class::OutputPatch
                | Class::Points
                | Class::Lines
                | Class::Triangles
        );
        if typed && Self::words_of(inner).is_none_or(|count| count > 4) {
            self.wrong(place, "X3037", &[b"elements of typed buffers and textures must fit in four 32-bit quantities"]);
        }
    }

    /// 型の持つ32ビットの数。物があれば無い。
    ///
    /// # 契約
    /// - 拒む: 物があれば `None`
    /// - 後: 型の持つ32ビットの数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Type) -> Option<u32>)]
    fn words_of(kind: &Type) -> Option<u32> {
        match &kind.kind {
            Kind::Number(number) => {
                let width = if number.scalar == Scalar::Double { 2 } else { 1 };
                Some(u32::from(number.shape.size()).saturating_mul(width))
            }
            Kind::Struct(shape) => {
                shape.members().iter().try_fold(0u32, |sum, member| Some(sum.saturating_add(Self::words_of(&member.kind)?)))
            }
            Kind::Array(inner, count) => Some(Self::words_of(inner)?.saturating_mul(*count)),
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) => None,
        }
    }

    /// 名前の後ろの `[ ]` を読み、並びの型にする。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 名前の後ろの `[ ]` を読み、並びの型にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Type) -> Result<Shaped, Halt>)]
    pub(super) fn dimensions(&mut self, inner: Type) -> Result<Shaped, Halt> {
        let (mut sizes, mut sound) = (Vec::new(), true);
        let open = self.read.glance(0)?.place;
        let start = self.read.last;
        while self.read.eat(b"[")? {
            if self.read.eat(b"]")? {
                if !sizes.is_empty() {
                    self.wrong(span(start, self.read.last), "X3073", &[b"secondary array dimensions must be explicit"]);
                }
                sizes.push(0);
                continue;
            }
            let size = self.expression(super::expression::Start::Tight)?;
            self.expect(b"]")?;
            let place = span(start, self.read.last);
            let Some(size) = size else {
                sizes.push(0);
                continue;
            };
            match self.constant(&size) {
                None => {
                    self.wrong(place, "X3058", &[b"array dimensions must be literal scalar expressions"]);
                    sound = false;
                }
                Some(count) => if let Some(count) = u32::try_from(count).ok().filter(|_| (1..=LONGEST).contains(&count)) { sizes.push(count) } else {
                    self.wrong(place, "X3059", &[b"array dimension must be between 1 and 65536"]);
                    sound = false;
                },
            }
        }
        if sizes.is_empty() {
            return Ok(Shaped { kind: inner, sound, open });
        }
        let (constant, uniform) = (inner.constant, inner.uniform);
        let base = Type { constant: false, uniform: false, ..inner };
        let made = sizes.into_iter().rev().fold(base, |own, count| Kind::Array(Rc::new(own), count).into());
        Ok(Shaped { kind: Type { constant, uniform, ..made }, sound, open })
    }
}
