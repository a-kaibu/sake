//! 型を宣言の形に書く。

use sake_num::{Absent, OrAbsent as _};

use super::cursor::Reader;
use super::types::{Cv, Modifiers, Ty};

/// `text` に宣言子を続ける。空白で始まらなければ空白を挟む。
pub(super) fn joined(mut text: Vec<u8>, declarator: &[u8]) -> Vec<u8> {
    text.extend_from_slice(&spaced(declarator));
    text
}

/// 宣言子の前に要る空白を足す。
fn spaced(declarator: &[u8]) -> Vec<u8> {
    if declarator.is_empty() || declarator.starts_with(b" ") {
        declarator.to_vec()
    } else {
        [b" ".as_slice(), declarator].concat()
    }
}

/// 語とその後の空白 (語が無ければ何も)。
pub(super) fn then_space(word: &[u8]) -> Vec<u8> {
    if word.is_empty() { Vec::new() } else { [word, b" "].concat() }
}

impl Reader<'_> {
    /// `declarator` (名前や `*`) を囲んで型を書く。
    pub(super) fn render(&self, ty: &Ty, declarator: &[u8]) -> Vec<u8> {
        match ty {
            Ty::Base { name, cv, unaligned } => {
                let mut out = name.clone();
                if cv.any() {
                    out.push(b' ');
                    out.extend_from_slice(cv.word().as_bytes());
                }
                let word = self.keyword("__unaligned");
                if *unaligned && !word.is_empty() {
                    out.push(b' ');
                    out.extend_from_slice(&word);
                }
                joined(out, declarator)
            }
            Ty::Pointer { mark, cv, modifiers, tail, returned, to } => match &**to {
                Ty::Function { convention, class, .. } => {
                    // 返す関数へのポインタの cv を Windows は書かない
                    let own = if *returned { "" } else { cv.word() };
                    let class = match class {
                        Some(class) => [b" ".as_slice(), class, b"::"].concat(),
                        None => Vec::new(),
                    };
                    let inner = [b"(".as_slice(), convention, &class, mark, own.as_bytes(), tail, declarator, b")"].concat();
                    self.render_function(to, &inner)
                }
                Ty::Array { cv: element_cv, dimensions, element } => {
                    let before = if element_cv.any() { [element_cv.word().as_bytes(), b" "].concat() } else { Vec::new() };
                    let marks = self.pointer_marks(mark, *cv, *modifiers, tail);
                    let inner = [b"(".as_slice(), &before, &marks, &spaced(declarator), b")", dimensions].concat();
                    self.render(element, &inner)
                }
                other @ (Ty::Base { .. } | Ty::Pointer { .. }) => {
                    let marks = self.pointer_marks(mark, *cv, *modifiers, tail);
                    self.render(other, &[marks, spaced(declarator)].concat())
                }
            },
            Ty::Function { convention, .. } => {
                let start = declarator.iter().take_while(|&&byte| byte == b' ').count();
                let trimmed = declarator.get(start..).absent_default(Absent::PastEnd);
                let head = if trimmed.is_empty() { convention.clone() } else { then_space(convention) };
                self.render_function(ty, &[head.as_slice(), trimmed].concat())
            }
            Ty::Array { dimensions, element, .. } => self.render(element, &[declarator, dimensions].concat()),
        }
    }

    /// ポインタの印と後の語。
    fn pointer_marks(&self, mark: &[u8], cv: Cv, modifiers: Modifiers, tail: &[u8]) -> Vec<u8> {
        let mut out = mark.to_vec();
        for (on, word) in [(modifiers.ptr64, "__ptr64"), (modifiers.restrict, "__restrict")] {
            let word = self.keyword(word);
            if on && !word.is_empty() {
                out.push(b' ');
                out.extend_from_slice(&word);
            }
        }
        if cv.any() {
            out.push(b' ');
            out.extend_from_slice(cv.word().as_bytes());
        }
        out.extend_from_slice(tail);
        out
    }

    /// `inner` の後に引数と修飾を続け、戻り値の型で囲む。
    fn render_function(&self, function: &Ty, inner: &[u8]) -> Vec<u8> {
        let Ty::Function { returns, arguments, this, .. } = function else { return inner.to_vec() };
        let declarator = [inner, b"(", arguments, b")", this].concat();
        match returns {
            Some(returns) => self.render(returns, &declarator),
            None => declarator,
        }
    }
}
