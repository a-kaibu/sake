//! 型と物の書き表し方。
use super::*;

impl Display for Number {
    /// 言語での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 言語での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        out.write_str(match self.major {
            Major::Free => "",
            Major::Row => "row_major ",
            Major::Column => "column_major ",
        })?;
        out.write_str(match self.norm {
            Norm::Plain => "",
            Norm::Signed => "snorm ",
            Norm::Unsigned => "unorm ",
        })?;
        out.write_str(self.scalar.name())?;
        match self.shape.flat() {
            Shape::One => Ok(()),
            Shape::Vector(count) => write!(out, "{count}"),
            Shape::Matrix(rows, columns) => write!(out, "{rows}x{columns}"),
        }
    }
}

impl Object {
    /// 要素の型を持たない物の型。
    ///
    /// # 契約
    /// - 後: 要素の型を持たない物の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Class) -> Type)]
    pub(crate) fn plain(class: Class) -> Type {
        Kind::Object(Rc::new(Self { class, element: None, count: None })).into()
    }
}

impl Display for Object {
    /// 言語での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 言語での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        out.write_str(self.class.name())?;
        let Some(element) = &self.element else { return Ok(()) };
        match self.count.filter(|_| matches!(self.class, Class::InputPatch | Class::OutputPatch)) {
            Some(count) => write!(out, "<{element},{count}>"),
            None => write!(out, "<{element}>"),
        }
    }
}

impl Display for Type {
    /// 誤りの文での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 誤りの文での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        for prefix in [(self.constant, "const "), (self.uniform, "const "), (matches!(self.label, Label::Alias(_)), "typedef ")] {
            if prefix.0 {
                out.write_str(prefix.1)?;
            }
        }
        match &self.kind {
            Kind::Void => out.write_str("void"),
            Kind::Null => out.write_str("null"),
            Kind::Text => out.write_str("string"),
            Kind::Number(number) => number.fmt(out),
            Kind::Object(object) => object.fmt(out),
            Kind::Struct(shape) => {
                let name = String::from_utf8_lossy(&shape.name);
                let mark = if shape.word == "interface" { "*" } else { "" };
                let name = if name.is_empty() { "<unnamed>".into() } else { name };
                write!(out, "{} {name}{mark}", shape.word)
            }
            Kind::Array(..) => {
                self.innermost().bare(out)?;
                let mut own = self;
                while let Some((element, count)) = own.as_array() {
                    write!(out, "[{count}]")?;
                    own = element;
                }
                Ok(())
            }
        }
    }
}

impl Type {
    /// 書き換えの印を除いて書く。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 書き換えの印を除いて書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    pub(super) fn bare(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let own = Self { constant: false, uniform: false, label: self.label.clone(), kind: self.kind.clone() };
        own.fmt(out)
    }
}
