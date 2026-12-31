//! 固定の機能の名前のうち、段の間と頂点の入力を通るもの: `gl_FrontColor` と画素の段の `gl_Color`、`gl_TexCoord`、
//! `gl_MultiTexCoord0` から `gl_MultiTexCoord7`。

use crate::Refused;
use crate::arrays::value;
use crate::tokens::Token;

/// `gl_TexCoord` の要素の数の上限。
const COORDS: u32 = 8;

/// 単位ごとのテクスチャの座標の名前。単位の数 (`sake_gl::state::UNITS`) だけある。
pub(crate) const UNITS: [&str; 8] = ["gl_MultiTexCoord0", "gl_MultiTexCoord1", "gl_MultiTexCoord2", "gl_MultiTexCoord3", "gl_MultiTexCoord4", "gl_MultiTexCoord5", "gl_MultiTexCoord6", "gl_MultiTexCoord7"];

/// 語 `token` が名前 `word` か。
fn is_word(token: Option<&Token>, word: &[u8]) -> bool {
    matches!(token, Some(Token::Word(text)) if text == word)
}

/// 語 `token` が記号 `mark` か。
fn is_mark(token: Option<&Token>, mark: &[u8]) -> bool {
    matches!(token, Some(Token::Mark(text)) if text == mark)
}

/// ソースの `gl_TexCoord` の要素の数。宣言し直せばその数、無ければ字で書いた番号の一番後ろの次の数。使わなければ 0。
///
/// # Errors
///
/// 宣言し直さずに字でない番号で指すか、数が上限を超えれば [`Refused`]。
pub(crate) fn coords(tokens: &[Token]) -> Result<u8, Refused> {
    let mut declared = None;
    let mut used = 0_u32;
    let mut unsized_index = false;
    for (at, token) in tokens.iter().enumerate() {
        if !is_word(Some(token), b"gl_TexCoord") {
            continue;
        }
        let after = |ahead: usize| tokens.get(at.saturating_add(ahead));
        let number = match after(2) {
            Some(Token::Integer(text)) if is_mark(after(1), b"[") && is_mark(after(3), b"]") => value(text),
            _ => None,
        };
        if is_word(at.checked_sub(1).and_then(|before| tokens.get(before)), b"vec4") {
            declared = Some(number.ok_or(Refused::Syntax)?);
        } else if let Some(number) = number {
            used = used.max(number.saturating_add(1));
        } else {
            unsized_index = true;
        }
    }
    let size = match declared {
        // 宣言した数の外を指せば、番号を調べる所が誤りにする。
        Some(declared) if declared > 0 => declared,
        Some(_) => return Err(Refused::Invalid),
        None if unsized_index => return Err(Refused::Syntax),
        None => used,
    };
    u8::try_from(size).ok().filter(|&size| u32::from(size) <= COORDS).ok_or(Refused::Syntax)
}
