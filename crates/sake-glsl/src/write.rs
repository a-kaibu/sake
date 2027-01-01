//! 式と文を HLSL で書く。

use sake_num::{Absent, OrAbsent as _};

use crate::algebra::{Operator, Sides};
use crate::kind::Kind;
use crate::tree::{Expr, Node, Statement};

/// 括弧に入れた引数の並び。
fn list(out: &mut String, parts: &[Expr]) {
    out.push('(');
    for (at, part) in parts.iter().enumerate() {
        out.push_str(if at == 0 { "" } else { ", " });
        written(out, part);
    }
    out.push(')');
}

/// 式を HLSL で書く。
pub(crate) fn written(out: &mut String, expr: &Expr) {
    match &expr.node {
        Node::Literal(text) => out.push_str(&String::from_utf8_lossy(text)),
        Node::Name(name) => out.push_str(name),
        Node::Build(parts) => {
            // 一つの値は型の付け替え、複数は成分を並べた組み立て。
            if parts.len() == 1 {
                out.push_str(&format!("({})", expr.kind.hlsl()));
            } else {
                out.push_str(expr.kind.hlsl());
            }
            list(out, parts);
        }
        Node::Columns(parts) => {
            // HLSL の組み立ては行の順なので、列を行に並べた行列を作って転置する。
            out.push_str("transpose(");
            let (columns, rows) = expr.kind.shape().absent(Absent::Unset, (0, 0));
            out.push_str(&format!("float{columns}x{rows}"));
            list(out, parts);
            out.push(')');
        }
        Node::Call(name, parts) | Node::Invoke(name, parts, _) => {
            out.push_str(name);
            list(out, parts);
        }
        Node::Componentwise(parts) => {
            out.push('(');
            for (at, part) in parts.iter().enumerate() {
                out.push_str(if at == 0 { "" } else { " * " });
                written(out, part);
            }
            out.push(')');
        }
        Node::Sample(name, at, level) => {
            let method = if level.is_some() { "SampleLevel" } else { "Sample" };
            out.push_str(&format!("u_{name}.{method}(s_{name}, "));
            written(out, at);
            if let Some(level) = level {
                out.push_str(", ");
                written(out, level);
            }
            out.push(')');
        }
        Node::Element(array, index) => {
            out.push_str(array);
            out.push('[');
            written(out, index);
            out.push(']');
        }
        Node::Pick(value, letters) => {
            written(out, value);
            out.push('.');
            out.push_str(letters);
        }
        Node::Negate(value) => {
            out.push_str("(-");
            written(out, value);
            out.push(')');
        }
        Node::Not(value) => {
            out.push_str("(!");
            written(out, value);
            out.push(')');
        }
        Node::Select(condition, then, other) => {
            out.push('(');
            written(out, condition);
            out.push_str(" ? ");
            written(out, then);
            out.push_str(" : ");
            written(out, other);
            out.push(')');
        }
        Node::Binary(operator, left, right) => binary(out, *operator, left, right),
    }
}

/// 二つの値の演算。
fn binary(out: &mut String, operator: Operator, left: &Expr, right: &Expr) {
    // 行列との積は線形代数の積。定数は列ごとのレジスタなので、`mul` の順は GLSL と同じ。
    let algebra = operator.linear(Sides { left: left.kind, right: right.kind });
    // ベクトルと行列の `==` と `!=` は、全ての成分を一つの `bool` にする。
    let whole = left.kind.components() > 1 || right.kind.components() > 1;
    out.push_str(if whole && operator == Operator::Equal {
        "all("
    } else if whole && operator == Operator::NotEqual {
        "any("
    } else if algebra {
        "mul("
    } else {
        "("
    });
    written(out, left);
    out.push(' ');
    out.push_str(if algebra { "," } else { operator.mark() });
    out.push(' ');
    written(out, right);
    out.push(')');
}

/// 文の並び。
pub(crate) fn body(out: &mut String, statements: &[Statement]) {
    for statement in statements {
        out.push_str("    ");
        single(out, statement);
    }
}

/// 配列の全ての要素を 0 にする文。
pub(crate) fn zeroed(out: &mut String, name: &str, kind: Kind, length: u16) {
    let held = kind.hlsl();
    for at in 0..length {
        out.push_str(&format!("    {name}[{at}] = ({held})0;\n"));
    }
}

/// `{ }` で括った文の並び。
fn braced(out: &mut String, statements: &[Statement]) {
    out.push_str("{\n");
    body(out, statements);
    out.push_str("    }\n");
}

/// 一つの文。
fn single(out: &mut String, statement: &Statement) {
    let value = match statement {
        Statement::Declare(name, kind, value) => {
            let held = kind.hlsl();
            out.push_str(&format!("{held} {name} = "));
            if value.is_none() {
                out.push_str(&format!("({held})0"));
            }
            value.as_ref()
        }
        Statement::Array(name, kind, length) => {
            let held = kind.hlsl();
            out.push_str(&format!("{held} {name}[{length}];\n"));
            return zeroed(out, name, *kind, *length);
        }
        Statement::Assign(target, value) => {
            written(out, &target.read(value.kind));
            out.push_str(" = ");
            Some(value)
        }
        Statement::Return(value) => {
            out.push_str("return ");
            value.as_ref()
        }
        Statement::Invoke(called, arguments, ..) => {
            out.push_str(called);
            list(out, arguments);
            None
        }
        Statement::Block(inner) => return braced(out, inner),
        Statement::If(condition, then, other) => {
            out.push_str("if (");
            written(out, condition);
            out.push_str(") ");
            braced(out, then);
            out.push_str("    else ");
            return braced(out, other);
        }
        Statement::Loop(inner) => {
            out.push_str("[loop] while (true) ");
            return braced(out, inner);
        }
        Statement::Discard => {
            out.push_str("discard");
            None
        }
        Statement::Break => {
            out.push_str("break");
            None
        }
        Statement::Continue => {
            out.push_str("continue");
            None
        }
    };
    if let Some(value) = value {
        written(out, value);
    }
    out.push_str(";\n");
}
