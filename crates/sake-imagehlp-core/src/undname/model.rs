//! 型の形。

/// const と volatile の組。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Cv {
    constant: bool,
    volatile: bool,
}

impl Cv {
    /// 0 から 3 の番号 (const が下の桁)。
    pub(super) const fn of(code: u8) -> Option<Self> {
        match code {
            0..=3 => Some(Self { constant: code & 1 != 0, volatile: code & 2 != 0 }),
            _ => None,
        }
    }

    pub(super) const fn any(self) -> bool {
        self.constant || self.volatile
    }

    pub(super) const fn joined(self, other: Self) -> Self {
        Self { constant: self.constant || other.constant, volatile: self.volatile || other.volatile }
    }

    pub(super) const fn word(self) -> &'static str {
        match (self.constant, self.volatile) {
            (false, false) => "",
            (true, false) => "const",
            (false, true) => "volatile",
            (true, true) => "const volatile",
        }
    }
}

/// ポインタの MS の修飾。
#[derive(Clone, Copy, Default)]
pub(super) struct Modifiers {
    pub(super) ptr64: bool,
    pub(super) restrict: bool,
    pub(super) unaligned: bool,
}

/// 型。
#[derive(Clone)]
pub(super) enum Ty {
    Base { name: Vec<u8>, cv: Cv, unaligned: bool },
    /// ポインタか参照。`mark` は `*`・`&`・`&&`・`^`・`%`・`Class::*`、`tail` は変数の記憶域が後に足す語。
    Pointer { mark: Vec<u8>, cv: Cv, modifiers: Modifiers, tail: Vec<u8>, returned: bool, to: Box<Ty> },
    /// 関数 (指す先か、テンプレートの引数)。メンバー関数へのポインタは `class` を持つ。
    Function { convention: Vec<u8>, returns: Option<Box<Ty>>, arguments: Vec<u8>, this: Vec<u8>, class: Option<Vec<u8>> },
    Array { cv: Cv, dimensions: Vec<u8>, element: Box<Ty> },
}

/// 型がある所。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Plain,
    Argument,
    Return,
}

impl Ty {
    /// `cv` を足した型。ポインタは指す先の型に足し、関数は変わらない。
    pub(super) fn qualified(self, more: Cv) -> Self {
        match self {
            Self::Base { name, cv, unaligned } => Self::Base { name, cv: cv.joined(more), unaligned },
            Self::Array { cv, dimensions, element } => Self::Array { cv: cv.joined(more), dimensions, element },
            Self::Pointer { mark, cv, modifiers, tail, returned, to } => {
                let to = match *to {
                    Self::Base { name, cv: own, unaligned } => Self::Base { name, cv: own.joined(more), unaligned },
                    other @ (Self::Pointer { .. } | Self::Function { .. } | Self::Array { .. }) => other,
                };
                Self::Pointer { mark, cv, modifiers, tail, returned, to: Box::new(to) }
            }
            function @ Self::Function { .. } => function,
        }
    }
}

/// 修飾を持たない型。
pub(super) fn base(name: &str) -> Ty {
    Ty::Base { name: name.into(), cv: Cv::default(), unaligned: false }
}
