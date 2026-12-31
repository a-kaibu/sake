//! 型の符号化。

use super::cursor::Reader;
use super::function::Level;
use super::flag::NAME_ONLY;
pub(super) use super::model::{Cv, Modifiers, Place, Ty, base};

/// 組み込みの型の 1 字。
const fn builtin(code: u8) -> Option<&'static str> {
    Some(match code {
        b'C' => "signed char",
        b'D' => "char",
        b'E' => "unsigned char",
        b'F' => "short",
        b'G' => "unsigned short",
        b'H' => "int",
        b'I' => "unsigned int",
        b'J' => "long",
        b'K' => "unsigned long",
        b'M' => "float",
        b'N' => "double",
        b'O' => "long double",
        b'X' => "void",
        _ => return None,
    })
}

/// `_` の後の 1 字の型。
const fn extended_builtin(code: u8) -> Option<&'static str> {
    Some(match code {
        b'D' => "__int8",
        b'E' => "unsigned __int8",
        b'F' => "__int16",
        b'G' => "unsigned __int16",
        b'H' => "__int32",
        b'I' => "unsigned __int32",
        b'J' => "__int64",
        b'K' => "unsigned __int64",
        b'L' => "__int128",
        b'M' => "unsigned __int128",
        b'N' => "bool",
        b'Q' => "char8_t",
        b'S' => "char16_t",
        b'U' => "char32_t",
        b'W' => "wchar_t",
        _ => return None,
    })
}

impl Reader<'_> {
    /// 型 1 つ。
    pub(super) fn ty(&mut self, place: Place) -> Option<Ty> {
        self.deeper(64, |reader| reader.ty_here(place))
    }

    fn ty_here(&mut self, place: Place) -> Option<Ty> {
        let code = self.next()?;
        if let Some(name) = builtin(code) {
            return Some(base(name));
        }
        match code {
            b'_' => Some(base(extended_builtin(self.next()?)?)),
            b'T' => self.named("union "),
            b'U' => self.named("struct "),
            b'V' => self.named("class "),
            b'W' => match self.next()? {
                b'0'..=b'7' => self.named("enum "),
                _ => None,
            },
            // 配列は引数の型にならない (指す先か戻り値だけ)
            b'Y' if place != Place::Argument => self.array(Cv::default()),
            b'A' => self.pointer(b"&", Cv::default(), place),
            b'B' => self.pointer(b"&", Cv::of(2)?, place),
            b'P' | b'Q' | b'R' | b'S' => self.pointer(b"*", Cv::of(code.checked_sub(b'P')?)?, place),
            // 記憶域が先にある型 (戻り値、テンプレートの引数)
            b'?' => {
                let cv = self.cv_letter()?;
                let mut ty = self.ty(Place::Plain)?;
                if let Ty::Base { cv: own, .. } = &mut ty {
                    *own = own.joined(cv);
                }
                Some(ty)
            }
            b'$' if self.eat(b'$') => self.dollar_type(place),
            _ => None,
        }
    }

    /// 種類の語を持つ名前の型。
    fn named(&mut self, keyword: &str) -> Option<Ty> {
        let name = self.type_name()?;
        let name = if self.flag(NAME_ONLY) { name } else { [keyword.as_bytes(), &name].concat() };
        Some(Ty::Base { name, cv: Cv::default(), unaligned: false })
    }

    /// `$$X` の型。
    fn dollar_type(&mut self, place: Place) -> Option<Ty> {
        match self.next()? {
            b'C' => {
                let cv = self.cv_letter()?;
                Some(self.ty(place)?.qualified(cv))
            }
            b'A' => {
                let class = match self.next()? {
                    b'8' => Some(self.type_name()?),
                    b'6' => None,
                    _ => return None,
                };
                self.function_type(class)
            }
            b'B' => {
                self.expect(b'Y')?;
                self.array(Cv::default())
            }
            b'Q' => self.pointer(b"&&", Cv::default(), place),
            b'R' => self.pointer(b"&&", Cv::of(2)?, place),
            b'T' => Some(base("std::nullptr_t")),
            _ => None,
        }
    }

    /// 次元の数と大きさ、要素の型。
    fn array(&mut self, cv: Cv) -> Option<Ty> {
        let (negative, count) = self.number()?;
        if negative || count == 0 || count > 64 {
            return None;
        }
        let mut dimensions = Vec::new();
        for _ in 0..count {
            dimensions.push(b'[');
            dimensions.extend_from_slice(&self.signed()?);
            dimensions.push(b']');
        }
        let element = self.ty(Place::Plain)?;
        Some(Ty::Array { cv, dimensions, element: Box::new(element) })
    }

    /// 関数の型 (`P6`・`$$A6`) かメンバー関数の型 (`P8 Class@@`)。
    fn function_type(&mut self, class: Option<Vec<u8>>) -> Option<Ty> {
        let signature = self.function_rest(class.is_some(), Level::Inside)?;
        let super::function::Signature { convention, returns, arguments, this, .. } = signature;
        Some(Ty::Function { convention, returns, arguments, this, class })
    }

    /// `E` `I` `F` を読む。
    pub(super) fn modifiers(&mut self) -> Modifiers {
        let mut modifiers = Modifiers::default();
        loop {
            match self.peek() {
                Some(b'E') => modifiers.ptr64 = true,
                Some(b'I') => modifiers.restrict = true,
                Some(b'F') => modifiers.unaligned = true,
                _ => return modifiers,
            }
            self.skip(1);
        }
    }

    /// ポインタか参照の字の後。`own` は自分の cv。
    fn pointer(&mut self, mark: &[u8], own: Cv, place: Place) -> Option<Ty> {
        let mut mark = mark.to_vec();
        // C++/CLI: ハンドルと追跡参照
        while self.eat_str(b"$A") {
            mark = if mark == b"*" { b"^".to_vec() } else { b"%".to_vec() };
        }
        let modifiers = self.modifiers();
        let code = self.peek()?;
        let to = if let b'6'..=b'9' = code {
            self.skip(1);
            let class = if code >= b'8' { Some(self.type_name()?) } else { None };
            self.function_type(class)?
        } else {
            let (cv, class) = match self.next()? {
                letter @ b'A'..=b'D' => (Cv::of(letter.checked_sub(b'A')?)?, None),
                letter @ b'Q'..=b'T' => (Cv::of(letter.checked_sub(b'Q')?)?, Some(self.type_name()?)),
                _ => return None,
            };
            if let Some(class) = class {
                mark = [class.as_slice(), b"::", &mark].concat();
            }
            let mut target = if self.eat(b'Y') { self.array(cv)? } else { self.ty(Place::Plain)? };
            match &mut target {
                Ty::Base { cv: own, unaligned, .. } => {
                    *own = own.joined(cv);
                    *unaligned = *unaligned || modifiers.unaligned;
                }
                // const ポインタを指すポインタ: cv の字は内側のもの
                Ty::Pointer { cv: own, .. } => *own = own.joined(cv),
                Ty::Function { .. } | Ty::Array { .. } => {}
            }
            target
        };
        Some(Ty::Pointer { mark, cv: own, modifiers, tail: Vec::new(), returned: place == Place::Return, to: Box::new(to) })
    }

    /// 変数の型の後の記憶域: `E` と cv の字 (メンバーへのポインタはクラスも)。
    pub(super) fn storage(&mut self, ty: Ty) -> Option<Ty> {
        let mut wide = false;
        while self.eat(b'E') {
            wide = true;
        }
        let cv = match self.next()? {
            letter @ b'A'..=b'D' => Cv::of(letter.checked_sub(b'A')?)?,
            letter @ b'Q'..=b'T' => {
                self.type_name()?;
                Cv::of(letter.checked_sub(b'Q')?)?
            }
            _ => return None,
        };
        Some(match ty {
            // 記憶域の cv は変数の自分のもので、ポインタの cv の代わりになる
            Ty::Pointer { mark, modifiers, mut tail, returned, to, .. } => {
                if cv.any() {
                    tail.push(b' ');
                    tail.extend_from_slice(cv.word().as_bytes());
                }
                let word = self.keyword("__ptr64");
                if wide && !word.is_empty() {
                    tail.push(b' ');
                    tail.extend_from_slice(&word);
                }
                Ty::Pointer { mark, cv: Cv::default(), modifiers, tail, returned, to }
            }
            Ty::Base { name, cv: own, unaligned } => Ty::Base { name, cv: own.joined(cv), unaligned },
            other @ (Ty::Function { .. } | Ty::Array { .. }) => other,
        })
    }

    /// 型だけの名前 (type_info::name): `?` と記憶域の字、または型。
    pub(super) fn data_type(&mut self) -> Option<Vec<u8>> {
        let ty = if self.eat(b'?') {
            let cv = self.cv_letter()?;
            match self.ty(Place::Plain)? {
                Ty::Base { name, cv: own, unaligned } => Ty::Base { name, cv: own.joined(cv), unaligned },
                other @ (Ty::Pointer { .. } | Ty::Function { .. } | Ty::Array { .. }) => other,
            }
        } else {
            self.ty(Place::Plain)?
        };
        Some(self.render(&ty, b""))
    }
}
