//! 演算子と修飾の表。

/// `?X` の演算子。
pub(super) const fn operator(code: u8) -> Option<&'static str> {
    Some(match code {
        b'2' => "operator new",
        b'3' => "operator delete",
        b'4' => "operator=",
        b'5' => "operator>>",
        b'6' => "operator<<",
        b'7' => "operator!",
        b'8' => "operator==",
        b'9' => "operator!=",
        b'A' => "operator[]",
        b'C' => "operator->",
        b'D' => "operator*",
        b'E' => "operator++",
        b'F' => "operator--",
        b'G' => "operator-",
        b'H' => "operator+",
        b'I' => "operator&",
        b'J' => "operator->*",
        b'K' => "operator/",
        b'L' => "operator%",
        b'M' => "operator<",
        b'N' => "operator<=",
        b'O' => "operator>",
        b'P' => "operator>=",
        b'Q' => "operator,",
        b'R' => "operator()",
        b'S' => "operator~",
        b'T' => "operator^",
        b'U' => "operator|",
        b'V' => "operator&&",
        b'W' => "operator||",
        b'X' => "operator*=",
        b'Y' => "operator+=",
        b'Z' => "operator-=",
        _ => return None,
    })
}

/// `?_X` の演算子とコンパイラの作る名前。
pub(super) const fn extended(code: u8) -> Option<&'static str> {
    Some(match code {
        b'0' => "operator/=",
        b'1' => "operator%=",
        b'2' => "operator>>=",
        b'3' => "operator<<=",
        b'4' => "operator&=",
        b'5' => "operator|=",
        b'6' => "operator^=",
        b'7' => "`vftable'",
        b'8' => "`vbtable'",
        b'9' => "`vcall'",
        b'A' => "`typeof'",
        b'B' => "`local static guard'",
        b'C' => "`string'",
        b'D' => "`vbase destructor'",
        b'E' => "`vector deleting destructor'",
        b'F' => "`default constructor closure'",
        b'G' => "`scalar deleting destructor'",
        b'H' => "`vector constructor iterator'",
        b'I' => "`vector destructor iterator'",
        b'J' => "`vector vbase constructor iterator'",
        b'K' => "`virtual displacement map'",
        b'L' => "`eh vector constructor iterator'",
        b'M' => "`eh vector destructor iterator'",
        b'N' => "`eh vector vbase constructor iterator'",
        b'O' => "`copy constructor closure'",
        b'S' => "`local vftable'",
        b'T' => "`local vftable constructor closure'",
        b'U' => "operator new[]",
        b'V' => "operator delete[]",
        b'X' => "`placement delete closure'",
        b'Y' => "`placement delete[] closure'",
        _ => return None,
    })
}

/// `?__X` の名前。
pub(super) const fn doubly_extended(code: u8) -> Option<&'static str> {
    Some(match code {
        b'A' => "`managed vector constructor iterator'",
        b'B' => "`managed vector destructor iterator'",
        b'C' => "`eh vector copy constructor iterator'",
        b'D' => "`eh vector vbase copy constructor iterator'",
        b'G' => "`vector copy constructor iterator'",
        b'H' => "`vector vbase copy constructor iterator'",
        b'I' => "`managed vector copy constructor iterator'",
        b'J' => "`local static thread guard'",
        b'L' => "operator co_await",
        b'M' => "operator<=>",
        _ => return None,
    })
}

/// 関数の符号の字が言う公開の範囲。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    None,
    Private,
    Protected,
    Public,
}

impl Access {
    /// 書く語。
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Private => "private: ",
            Self::Protected => "protected: ",
            Self::Public => "public: ",
        }
    }
}

/// 関数の符号の字が言う種類。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Plain,
    Static,
    Virtual,
    /// 調整する thunk。
    Adjustor,
}

impl Kind {
    /// 書く語。
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Static => "static ",
            Self::Virtual | Self::Adjustor => "virtual ",
        }
    }
}

/// 関数の符号の字の公開の範囲、種類、`this` の有無。
pub(super) const fn member(code: u8) -> Option<(Access, Kind, bool)> {
    Some(match code {
        b'A' | b'B' => (Access::Private, Kind::Plain, true),
        b'C' | b'D' => (Access::Private, Kind::Static, false),
        b'E' | b'F' => (Access::Private, Kind::Virtual, true),
        b'G' | b'H' => (Access::Private, Kind::Adjustor, true),
        b'I' | b'J' => (Access::Protected, Kind::Plain, true),
        b'K' | b'L' => (Access::Protected, Kind::Static, false),
        b'M' | b'N' => (Access::Protected, Kind::Virtual, true),
        b'O' | b'P' => (Access::Protected, Kind::Adjustor, true),
        b'Q' | b'R' => (Access::Public, Kind::Plain, true),
        b'S' | b'T' => (Access::Public, Kind::Static, false),
        b'U' | b'V' => (Access::Public, Kind::Virtual, true),
        b'W' | b'X' => (Access::Public, Kind::Adjustor, true),
        b'Y' | b'Z' => (Access::None, Kind::Plain, false),
        _ => return None,
    })
}
