//! 一様変数の場所。配列は要素ごとに一つの場所を持つ。

use sake_glsl::Uniform;

use super::uniforms::fixed;

/// 場所の指す一様変数の要素。
pub(super) struct Target<'a> {
    pub(super) uniform: &'a Uniform,
    /// 要素の初めのレジスタ。
    pub(super) register: usize,
    /// この要素からの、配列の残りの要素の数。
    pub(super) left: usize,
}

/// 一様変数の使う場所の数。固定の行列は場所を使わない (guest/gl2texmatrix)。
fn seats(uniform: &Uniform) -> usize {
    if fixed(&uniform.name) { 0 } else { uniform.places() }
}

/// 場所 `place` の要素。
pub(super) fn targeted(uniforms: &[Uniform], place: usize) -> Option<Target<'_>> {
    let (mut first, mut register) = (0_usize, 0_usize);
    for uniform in uniforms {
        let element = place.checked_sub(first)?;
        if element < seats(uniform) {
            let register = register.saturating_add(element.saturating_mul(usize::from(uniform.kind.registers())));
            return Some(Target { uniform, register, left: seats(uniform).saturating_sub(element) });
        }
        first = first.saturating_add(seats(uniform));
        register = register.saturating_add(uniform.registers());
    }
    None
}

/// 名前 `name` の場所。配列の名前だけなら初めの要素。
pub(super) fn located(uniforms: &[Uniform], name: &[u8]) -> Option<usize> {
    let (base, element) = match name.strip_suffix(b"]") {
        Some(open) => {
            let at = open.iter().rposition(|&byte| byte == b'[')?;
            let digits = open.get(at.checked_add(1)?..)?;
            // 互換パックは `name[]` を `name[0]` と読む。
            let canonical = digits.iter().all(u8::is_ascii_digit) && (digits.len() <= 1 || !digits.starts_with(b"0"));
            let element: usize = if digits.is_empty() { 0 } else { core::str::from_utf8(digits).ok().filter(|_| canonical)?.parse().ok()? };
            (open.get(..at)?, Some(element))
        }
        None => (name, None),
    };
    let mut first = 0_usize;
    for uniform in uniforms {
        if uniform.name.as_slice() == base && !fixed(base) {
            return match element {
                // 配列でない名前にも `[0]` は書ける。
                Some(element) => (element < uniform.places()).then(|| first.saturating_add(element)),
                None => Some(first),
            };
        }
        first = first.saturating_add(seats(uniform));
    }
    None
}
