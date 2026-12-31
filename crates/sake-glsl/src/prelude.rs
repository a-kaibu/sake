//! 翻訳の足す HLSL の関数。引数の式を一度だけ計算するために、式に広げずに呼ぶ。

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

/// `outerProduct` の、引数の型が `kind` のもの。
pub(crate) fn outer(kind: Kind) -> String {
    format!("glsl_outer_{}", kind.hlsl())
}

/// 一辺 `order` の、対角が同じ値の行列。
pub(crate) fn diagonal(order: u8) -> String {
    format!("glsl_diagonal_{order}")
}

/// 一辺 `from` の行列から作る、一辺 `to` の行列。外の所は単位行列。
pub(crate) fn resized(from: u8, to: u8) -> String {
    format!("glsl_resized_{from}_{to}")
}

/// 一辺 `order` の行列の、`at` 番の列。
pub(crate) fn column(order: u8, at: u8) -> String {
    format!("glsl_column_{order}_{at}")
}

/// 一辺 `order` の行列の、行の順の成分を `part` で作る。
fn matrix(order: u8, part: impl Fn(u8, u8) -> String) -> String {
    let parts: Vec<String> = (0..order).flat_map(|row| (0..order).map(move |column| (row, column))).map(|(row, column)| part(row, column)).collect();
    format!("float{order}x{order}({})", parts.join(", "))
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
    for (order, kind) in [(2, Kind::Vec2), (3, Kind::Vec3), (4, Kind::Vec4)] {
        // 行は `c` の成分と `r` の積。
        let rows: Vec<String> = ["x", "y", "z", "w"].iter().take(order).map(|part| format!("c.{part} * r")).collect();
        let (name, held) = (outer(kind), kind.hlsl());
        out.push_str(&format!("float{order}x{order} {name}({held} c, {held} r) {{ return float{order}x{order}({}); }}\n", rows.join(", ")));
    }
    for to in 2..=4 {
        let body = matrix(to, |row, column| if row == column { "v".to_owned() } else { "0.0".to_owned() });
        out.push_str(&format!("float{to}x{to} {}(float v) {{ return {body}; }}\n", diagonal(to)));
        for at in 0..to {
            let parts: Vec<String> = (0..to).map(|row| format!("m._m{row}{at}")).collect();
            out.push_str(&format!("float{to} {}(float{to}x{to} m) {{ return float{to}({}); }}\n", column(to, at), parts.join(", ")));
        }
        for from in 2..=4 {
            let body = matrix(to, |row, column| if row < from && column < from { format!("m._m{row}{column}") } else { u8::from(row == column).to_string() + ".0" });
            out.push_str(&format!("float{to}x{to} {}(float{from}x{from} m) {{ return {body}; }}\n", resized(from, to)));
        }
    }
    out
}
