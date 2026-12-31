//! 翻訳の足す HLSL の関数。引数の式を一度だけ計算するために、式に広げずに呼ぶ。

use sake_num::{Absent, OrAbsent as _};

use crate::kind::Kind;
use crate::relational;

/// `mod(x, y)`。HLSL の `fmod` は負の数の丸め方が違う。
pub(crate) fn modulo(kind: Kind) -> String {
    format!("glsl_mod_{}", kind.hlsl())
}

/// ベクトルの比較の関数 `name` の、引数の型が `kind` のもの。
pub(crate) fn compared(name: &str, kind: Kind) -> String {
    format!("glsl_{name}_{}", kind.hlsl())
}

/// `outerProduct` の、答えが型 `kind` のもの。
pub(crate) fn outer(kind: Kind) -> String {
    format!("glsl_outer_{}", kind.hlsl())
}

/// 対角が同じ値の、型 `kind` の行列。
pub(crate) fn diagonal(kind: Kind) -> String {
    format!("glsl_diagonal_{}", kind.hlsl())
}

/// 行列 `from` から作る、行列 `to`。外の所は単位行列。
pub(crate) fn resized(from: Kind, to: Kind) -> String {
    format!("glsl_resized_{}_{}", from.hlsl(), to.hlsl())
}

/// 行列 `kind` の、`at` 番の列。
pub(crate) fn column(kind: Kind, at: u8) -> String {
    format!("glsl_column_{}_{at}", kind.hlsl())
}

/// 全ての行列の型。
const MATRICES: [Kind; 9] = [Kind::Mat2, Kind::Mat3, Kind::Mat4, Kind::Mat2x3, Kind::Mat2x4, Kind::Mat3x2, Kind::Mat3x4, Kind::Mat4x2, Kind::Mat4x3];

/// 型 `kind` の行列の、行の順の成分を `part` で作る。
fn matrix(kind: Kind, part: impl Fn(u8, u8) -> String) -> String {
    let (columns, rows) = kind.shape().absent(Absent::Unset, (0, 0));
    let parts: Vec<String> = (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column))).map(|(row, column)| part(row, column)).collect();
    format!("{}({})", kind.hlsl(), parts.join(", "))
}

/// 行列の足す関数の定義。
fn matrices(out: &mut String) {
    for to in MATRICES {
        let (columns, rows) = to.shape().absent(Absent::Unset, (0, 0));
        let held = to.hlsl();
        let body = matrix(to, |row, column| if row == column { "v".to_owned() } else { "0.0".to_owned() });
        out.push_str(&format!("{held} {}(float v) {{ return {body}; }}\n", diagonal(to)));
        for at in 0..columns {
            let parts: Vec<String> = (0..rows).map(|row| format!("m._m{row}{at}")).collect();
            out.push_str(&format!("float{rows} {}({held} m) {{ return float{rows}({}); }}\n", column(to, at), parts.join(", ")));
        }
        for from in MATRICES {
            let (across, down) = from.shape().absent(Absent::Unset, (0, 0));
            let body = matrix(to, |row, column| if row < down && column < across { format!("m._m{row}{column}") } else { u8::from(row == column).to_string() + ".0" });
            out.push_str(&format!("{held} {}({} m) {{ return {body}; }}\n", resized(from, to), from.hlsl()));
        }
        // `outerProduct(c, r)` の行は `c` の成分と `r` の積。
        let parts: Vec<String> = ["x", "y", "z", "w"].iter().take(rows.into()).map(|part| format!("c.{part} * r")).collect();
        out.push_str(&format!("{held} {}(float{rows} c, float{columns} r) {{ return {held}({}); }}\n", outer(to), parts.join(", ")));
    }
}

/// 翻訳の足す全ての関数の定義。
pub(crate) fn definitions() -> String {
    let mut out = String::new();
    for kind in [Kind::Float, Kind::Vec2, Kind::Vec3, Kind::Vec4] {
        let (name, held) = (modulo(kind), kind.hlsl());
        out.push_str(&format!("{held} {name}({held} x, {held} y) {{ return x - y * floor(x / y); }}\n"));
    }
    for (name, operator) in relational::COMPARISONS {
        for base in [Kind::Float, Kind::Int, Kind::Bool] {
            for size in 2..=4 {
                let Some(kind) = Kind::sized(base, size).filter(|_| relational::compares(name, base)) else { continue };
                let (name, held) = (compared(name, kind), kind.hlsl());
                out.push_str(&format!("bool{size} {name}({held} x, {held} y) {{ return x {operator} y; }}\n"));
            }
        }
    }
    matrices(&mut out);
    out
}
