//! 関数の符号化: `this` の修飾、呼び出し規約、戻り値、引数。

use super::OUT_MAX;
use super::cursor::{REMEMBERED, Reader};
use super::flag::{NO_ALLOCATION_LANGUAGE, NO_CV_THISTYPE, NO_MS_THISTYPE};
use super::types::{Cv, Place, Ty};

/// 関数の書かれる段。NO_ALLOCATION_LANGUAGE は宣言する関数の規約だけを除き、型の中の関数の規約は残る。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Declared,
    Inside,
}

/// 関数の宣言の部分。
pub(super) struct Signature {
    pub(super) convention: Vec<u8>,
    pub(super) returns: Option<Box<Ty>>,
    /// 戻り値が const か volatile の記憶域を持つ (`?B`)。
    pub(super) returns_qualified: bool,
    pub(super) arguments: Vec<u8>,
    pub(super) this: Vec<u8>,
}

impl Reader<'_> {
    /// `this` の修飾 (`this` があれば)、呼び出し規約、戻り値、引数。
    pub(super) fn function_rest(&mut self, has_this: bool, at: Level) -> Option<Signature> {
        let this = if has_this { self.this_qualifiers()? } else { Vec::new() };
        let convention = self.convention(at)?;
        let (returns, returns_qualified) = if self.eat(b'@') {
            (None, false)
        } else {
            let stored = self.peek() == Some(b'?');
            let ty = self.ty(Place::Return)?;
            let qualified = stored && matches!(&ty, Ty::Base { cv, .. } if cv.any());
            (Some(Box::new(ty)), qualified)
        };
        let arguments = if self.peek().is_none() {
            // 引数の符号化が欠けていても、Windows は関数を書く
            b" ?? ".to_vec()
        } else {
            let arguments = self.parameters()?;
            self.throws()?;
            arguments
        };
        Some(Signature { convention, returns, returns_qualified, arguments, this })
    }

    /// `E` `I` `F` と cv の字。関数の引数の後に書く形。
    fn this_qualifiers(&mut self) -> Option<Vec<u8>> {
        let modifiers = self.modifiers();
        let cv = self.cv_letter()?;
        let mut out: Vec<u8> = Vec::new();
        // どちらか一方の旗だけでは Windows は何も除かない
        let stripped = self.flag(NO_MS_THISTYPE) && self.flag(NO_CV_THISTYPE);
        if !stripped {
            out.extend_from_slice(cv.word().as_bytes());
        }
        let ms = !stripped;
        if ms {
            for (on, word) in [(modifiers.unaligned, "__unaligned"), (modifiers.restrict, "__restrict")] {
                let word = self.keyword(word);
                if on && !word.is_empty() {
                    if !out.is_empty() {
                        out.push(b' ');
                    }
                    out.extend_from_slice(&word);
                }
            }
        }
        let pointer = if modifiers.ptr64 && ms { self.keyword("__ptr64") } else { Vec::new() };
        if !out.is_empty() || !pointer.is_empty() {
            out.push(b' ');
            out.extend_from_slice(&pointer);
        }
        Some(out)
    }

    /// 呼び出し規約の語。
    pub(super) fn convention(&mut self, at: Level) -> Option<Vec<u8>> {
        let word = match self.next()? {
            b'A' | b'B' => "__cdecl",
            b'C' | b'D' => "__pascal",
            b'E' | b'F' => "__thiscall",
            b'G' | b'H' => "__stdcall",
            b'I' | b'J' => "__fastcall",
            b'K' | b'L' => "",
            b'M' | b'N' => "__clrcall",
            b'O' | b'P' => "__eabi",
            b'Q' => "__vectorcall",
            b'S' => "__swift_1",
            b'U' => "__swift_2",
            b'W' => "__swift_3",
            _ => return None,
        };
        let hidden = at == Level::Declared && self.flag(NO_ALLOCATION_LANGUAGE);
        Some(if hidden || word.is_empty() { Vec::new() } else { self.keyword(word) })
    }

    /// 例外の指定。
    fn throws(&mut self) -> Option<()> {
        if self.eat(b'Z') || self.eat_str(b"_E") {
            return Some(());
        }
        // 投げる型の並び
        self.parameters()?;
        Some(())
    }

    /// 引数の並び。`X` は void、型は `@` で終わるか `Z` (`...`)。
    pub(super) fn parameters(&mut self) -> Option<Vec<u8>> {
        if self.eat(b'X') {
            return Some(b"void".to_vec());
        }
        let mut out: Vec<u8> = Vec::new();
        let mut any = false;
        loop {
            let (text, last) = match self.peek()? {
                b'@' => {
                    self.skip(1);
                    break;
                }
                b'Z' => {
                    self.skip(1);
                    (b"...".to_vec(), true)
                }
                digit if digit.is_ascii_digit() => {
                    self.skip(1);
                    let ty = self.params.get(usize::from(digit.wrapping_sub(b'0'))).cloned()?;
                    (self.render(&ty, b""), false)
                }
                _ => {
                    let start = self.position();
                    let ty = self.ty(Place::Argument)?;
                    let text = self.render(&ty, b"");
                    // 1 字の型は覚えない
                    if self.position().saturating_sub(start) > 1 && self.params.len() < REMEMBERED {
                        self.params.push(ty);
                    }
                    (text, false)
                }
            };
            if any {
                out.push(b',');
            }
            any = true;
            out.extend_from_slice(&text);
            if out.len() >= OUT_MAX {
                return None;
            }
            if last {
                break;
            }
        }
        Some(out)
    }

    /// cv の字。
    pub(super) fn cv_letter(&mut self) -> Option<Cv> {
        Cv::of(self.next()?.checked_sub(b'A')?)
    }
}
