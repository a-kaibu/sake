//! 一様変数の場所。配列は要素ごとに一つの場所を持つ。

use sake_glsl::{Active, Uniform};
use sake_num::{Absent, OrAbsent as _};

use super::uniforms::fixed;

/// 場所の指す一様変数の要素。
pub(super) struct Target<'a> {
    pub(super) uniform: &'a Uniform,
    /// 要素の初めのレジスタ。
    pub(super) register: usize,
    /// この要素からの、配列の残りの要素の数。
    pub(super) left: usize,
}

/// 一様変数の使う場所の数。固定の行列 (guest/gl2texmatrix) と、有効でない一様変数は場所を使わず、配列は有効な一覧の長さだけ
/// (guest/gl2rect.golden)。一覧が無ければ、どれも有効とする。
fn seats(uniform: &Uniform, active: Option<&Active>) -> usize {
    if fixed(&uniform.name) {
        return 0;
    }
    let Some(active) = active else { return uniform.places() };
    let listed = active.uniforms.iter().find(|listed| listed.name == uniform.name);
    listed.map(|listed| listed.size.map(usize::from).absent(Absent::Unset, 1)).absent(Absent::NotFound, 0)
}

/// 場所 `place` の要素。
pub(super) fn targeted<'a>(uniforms: &'a [Uniform], active: Option<&Active>, place: usize) -> Option<Target<'a>> {
    let (mut first, mut register) = (0_usize, 0_usize);
    for uniform in uniforms {
        let element = place.checked_sub(first)?;
        let seats = seats(uniform, active);
        if element < seats {
            let register = register.saturating_add(element.saturating_mul(usize::from(uniform.kind.registers())));
            return Some(Target { uniform, register, left: seats.saturating_sub(element) });
        }
        first = first.saturating_add(seats);
        register = register.saturating_add(uniform.registers());
    }
    None
}

/// 名前 `name` の場所。配列の名前だけなら初めの要素。
pub(super) fn located(uniforms: &[Uniform], active: Option<&Active>, name: &[u8]) -> Option<usize> {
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
        let seats = seats(uniform, active);
        if uniform.name.as_slice() == base {
            // 配列でない名前にも `[0]` は書ける。
            let element = element.absent(Absent::Omitted, 0);
            return (element < seats).then(|| first.saturating_add(element));
        }
        first = first.saturating_add(seats);
    }
    None
}
