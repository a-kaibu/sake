//! 型の引数とベクトル・行列・物の型。
use super::*;

/// 種類 `class` の物の、要素の書き方。
///
/// # 契約
/// - 後: 種類 `class` の物の、要素の書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Class) -> Element)]
pub(super) const fn element(class: Class) -> Element {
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
    /// 型の引数に書かれた整数。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 型の引数に書かれた整数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<i64>, Halt>)]
    pub(super) fn argument(&mut self) -> Result<Option<i64>, Halt> {
        let expr = self.binary(super::super::expression::Start::Tight, crate::expression::SUM)?;
        Ok(expr.and_then(|expr| self.constant(&expr)))
    }

    /// `vector`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `<型, 数>` を省けば小数 4 個の、書かれた型と数のベクトル @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Type, Halt>)]
    pub(super) fn vector(&mut self) -> Result<Type, Halt> {
        let Some((inner, counts, place)) = self.generic(1)? else { return Ok(Type::number(Scalar::Float, Shape::Vector(4))) };
        let count = counts.first().copied().flatten();
        Ok(self.sized(inner, count.map(Shape::Vector), place, [("X3122", b"vector element type must be a scalar type"), ("X3052", b"vector dimension must be between 1 and 4")]))
    }

    /// `matrix`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `<型, 行, 列>` を省けば小数 4 行 4 列の、書かれた型と大きさの行列 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Type, Halt>)]
    pub(super) fn matrix(&mut self) -> Result<Type, Halt> {
        let Some((inner, counts, place)) = self.generic(2)? else { return Ok(Type::number(Scalar::Float, Shape::Matrix(4, 4))) };
        let mut counts = counts.into_iter().flatten();
        let shape = counts.next().zip(counts.next()).map(|(rows, columns)| Shape::Matrix(rows, columns));
        Ok(self.sized(inner, shape, place, [("X3123", b"matrix element type must be a scalar type"), ("X3053", b"matrix dimensions must be between 1 and 4")]))
    }

    /// `<型, 数, …>` を読む。答えは、型と、`count` 個の数と、全体の位置。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`。`<` が続かなければ `Ok(None)`
    /// - 後: 1 から 4 でない数は無い。`<` が続かなければ、答えは無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Option<(Type, Vec<Option<u8>>, Place)>, Halt>)]
    pub(super) fn generic(&mut self, count: usize) -> Result<Option<(Type, Vec<Option<u8>>, Place)>, Halt> {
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
    #[flux_rs::spec(fn(&mut Self, Type, Option<Shape>, Place, [(&str, &[u8]); 2]) -> Type)]
    pub(super) fn sized(&mut self, inner: Type, shape: Option<Shape>, place: Place, wrong: [(&str, &[u8]); 2]) -> Type {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Class) -> Result<Type, Halt>)]
    pub(super) fn object(&mut self, class: Class) -> Result<Type, Halt> {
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
    #[flux_rs::spec(fn(&mut Self, Class, &Type, Place) -> ())]
    pub(super) fn element(&mut self, class: Class, inner: &Type, place: Place) {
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
    #[flux_rs::spec(fn(&Type) -> Option<u32>)]
    pub(super) fn words_of(kind: &Type) -> Option<u32> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Type) -> Result<Shaped, Halt>)]
    pub(crate) fn dimensions(&mut self, inner: Type) -> Result<Shaped, Halt> {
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
            let size = self.expression(super::super::expression::Start::Tight)?;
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
