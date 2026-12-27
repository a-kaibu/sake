//! 型の名前と大きさ、中身の取り出し。
use super::*;

impl Scalar {
    /// 言語での名前。
    ///
    /// # 契約
    /// - 後: 言語での名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Uint => "uint",
            Self::Half => "half",
            Self::Float => "float",
            Self::Double => "double",
            Self::Min16Float => "min16float",
            Self::Min10Float => "min10float",
            Self::Min16Int => "min16int",
            Self::Min12Int => "min12int",
            Self::Min16Uint => "min16uint",
        }
    }

    /// 小数を持てるか。
    ///
    /// # 契約
    /// - 後: 小数を持てるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(crate) const fn floating(self) -> bool {
        matches!(self, Self::Half | Self::Float | Self::Double | Self::Min16Float | Self::Min10Float)
    }

    /// 符号の無い整数か。
    ///
    /// # 契約
    /// - 後: 符号の無い整数なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(crate) const fn unsigned(self) -> bool {
        matches!(self, Self::Uint | Self::Min16Uint)
    }
}

impl Shape {
    /// 数の個数。
    ///
    /// # 契約
    /// - 後: 数の個数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> u8)]
    pub(crate) const fn size(self) -> u8 {
        match self {
            Self::One => 1,
            Self::Vector(count) => count,
            Self::Matrix(rows, columns) => rows.saturating_mul(columns),
        }
    }

    /// 1行か1列の行列を並びとみなした形。
    ///
    /// # 契約
    /// - 後: 1行か1列の行列を並びとみなした形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(crate) const fn flat(self) -> Self {
        match self {
            Self::Matrix(1, count) => Self::Vector(count),
            Self::One | Self::Vector(_) | Self::Matrix(..) => self,
        }
    }
}

impl Number {
    /// 指定の無い数の型。
    ///
    /// # 契約
    /// - 後: 指定の無い数の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Scalar, Shape) -> Self)]
    pub(crate) const fn new(scalar: Scalar, shape: Shape) -> Self {
        Self { scalar, shape, norm: Norm::Plain, major: Major::Free }
    }
}

impl PartialEq for Struct {
    /// 同じ構造体か (名前ではなく、同じ宣言か)。
    ///
    /// # 契約
    /// - 後: 同じ構造体か (名前ではなく、同じ宣言か) @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number
    }
}

impl PartialEq for Kind {
    /// 同じ形の型か。
    ///
    /// # 契約
    /// - 後: 同じ形の型なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Void, Self::Void) | (Self::Null, Self::Null) | (Self::Text, Self::Text) => true,
            (Self::Number(left), Self::Number(right)) => left == right,
            (Self::Object(left), Self::Object(right)) => left == right,
            (Self::Struct(left), Self::Struct(right)) => left == right,
            (Self::Array(left, count), Self::Array(right, other)) => count == other && left.kind == right.kind,
            (Self::Void | Self::Null | Self::Text | Self::Number(_) | Self::Object(_) | Self::Struct(_) | Self::Array(..), _) => false,
        }
    }
}

impl PartialEq for Type {
    /// 指定と名前を除いて同じ型か。
    ///
    /// # 契約
    /// - 後: 指定と名前を除いて同じ型なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

impl From<Kind> for Type {
    /// 指定と名前の無い、形 `kind` の型。
    ///
    /// # 契約
    /// - 後: 指定と名前の無い、形 `kind` の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Kind) -> Self)]
    fn from(kind: Kind) -> Self {
        Self { constant: false, uniform: false, label: Label::Own, kind }
    }
}

impl Type {
    /// 数の型。
    ///
    /// # 契約
    /// - 後: 指定と名前の無い、`scalar` を `shape` の形に並べた型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Scalar, Shape) -> Self)]
    pub(crate) fn number(scalar: Scalar, shape: Shape) -> Self {
        Kind::Number(Number::new(scalar, shape)).into()
    }

    /// 書き換えられない型にする。
    ///
    /// # 契約
    /// - 後: 書き換えられない型にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(crate) const fn constant(mut self) -> Self {
        self.constant = true;
        self
    }

    /// 数ならその型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 数ならその型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<Number>)]
    pub(crate) const fn as_number(&self) -> Option<Number> {
        match self.kind {
            Kind::Number(number) => Some(number),
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..) => None,
        }
    }

    /// 物ならその型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 物ならその型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<&Rc<Object>>)]
    pub(crate) const fn as_object(&self) -> Option<&Rc<Object>> {
        match &self.kind {
            Kind::Object(object) => Some(object),
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Struct(_) | Kind::Array(..) => None,
        }
    }

    /// 構造体ならその型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 構造体ならその型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<&Rc<Struct>>)]
    pub(crate) const fn as_struct(&self) -> Option<&Rc<Struct>> {
        match &self.kind {
            Kind::Struct(shape) => Some(shape),
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Object(_) | Kind::Array(..) => None,
        }
    }

    /// 並びなら要素の型と長さ。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 並びなら要素の型と長さ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<(&Rc<Self>, u32)>)]
    pub(crate) const fn as_array(&self) -> Option<(&Rc<Self>, u32)> {
        match &self.kind {
            Kind::Array(element, count) => Some((element, *count)),
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Object(_) | Kind::Struct(_) => None,
        }
    }

    /// 中身を読む前の構造体 `own` を指す所を、中身を読んだものに替える。
    ///
    /// # 契約
    /// - 後: 型とその要素の中の、同じ宣言の構造体が `own` になる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Rc<Struct>) -> ())]
    pub(crate) fn complete(&mut self, own: &Rc<Struct>) {
        match &mut self.kind {
            Kind::Struct(shape) if shape == own => *shape = Rc::clone(own),
            Kind::Array(element, _) => Rc::make_mut(element).complete(own),
            Kind::Object(object) => {
                let mut inner = object.element.clone();
                if let Some(element) = inner.as_mut() {
                    element.complete(own);
                }
                Rc::make_mut(object).element = inner;
            }
            Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Struct(_) => {}
        }
    }

    /// 並びの一番内側の型。
    ///
    /// # 契約
    /// - 後: 並びの一番内側の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> &Self)]
    pub(crate) fn innermost(&self) -> &Self {
        self.as_array().map(|(element, _)| element.innermost()).absent(Absent::NotFound, self)
    }
}
