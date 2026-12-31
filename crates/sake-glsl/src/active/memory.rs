//! 変数の値の読み書き。

use sake_num::{Absent, OrAbsent as _};
use crate::expression::unspelled;
use crate::kind::Kind;
use crate::tree::{Expr, Node, Place};

use super::eval::{at_or, lane};
use super::run::Machine;
use super::value::{Cell, Known, Source, Sources};

/// 画素の段の読む、段の間の値の名前。利用者のものは `v_` を除き、固定の名前はそのまま。
fn passed(name: &str) -> Option<&str> {
    name.strip_prefix("i.v_").or_else(|| name.strip_prefix("i.").filter(|own| matches!(*own, "gl_FrontColor" | "gl_TexCoord")))
}

/// 頂点の段の、段の間の値 `name` の HLSL での名前。
pub(super) fn carried(name: &[u8]) -> String {
    let prefix = if name.starts_with(b"gl_") { "o." } else { "o.v_" };
    format!("{prefix}{}", String::from_utf8_lossy(name))
}

/// 関数の中だけの名前か。
fn local(name: &str) -> bool {
    !(name.starts_with("g_") || name.starts_with("o.") || name == "o_color")
}

impl Machine<'_> {
    pub(super) fn key(&self, name: &str) -> String {
        if local(name) { format!("{}/{name}", self.frame) } else { name.to_owned() }
    }

    /// 一様変数の要素の数。配列でなければ 1。
    fn length(&self, name: &[u8]) -> u16 {
        self.uniforms.iter().find(|uniform| uniform.name == name).and_then(|uniform| uniform.length).absent(Absent::NotFound, 1)
    }

    /// 名前の値。
    pub(super) fn named(&self, name: &str, kind: Kind) -> Vec<Cell> {
        let width = usize::from(kind.components());
        let input = |source: Source| vec![Cell::input(source); width];
        if let Some(uniform) = name.strip_prefix("u_") {
            return input(Source::Uniform(unspelled(uniform), 0));
        }
        if crate::MATRICES.iter().any(|&(matrix, _)| matrix == name) {
            return input(Source::Uniform(name.as_bytes().to_vec(), 0));
        }
        if let Some(attribute) = name.strip_prefix("i.a_") {
            return input(Source::Attribute(attribute.as_bytes().to_vec()));
        }
        if let Some(varying) = passed(name) {
            return input(Source::Varying(varying.as_bytes().to_vec()));
        }
        if name == "i.gl_Vertex" || name == "i.gl_Color" || name == "i.gl_Normal" || name.starts_with("i.gl_MultiTexCoord") {
            return input(Source::Attribute(name.trim_start_matches("i.").as_bytes().to_vec()));
        }
        self.env.get(&self.key(name)).cloned().absent(Absent::Unset, vec![Cell::constant(Known::Opaque); width])
    }

    /// 配列の要素の値。
    pub(super) fn element(&self, name: &str, kind: Kind, index: &Cell) -> Vec<Cell> {
        let width = usize::from(kind.components());
        let known = match index.known {
            Some(Known::Int(at)) => u16::try_from(at).ok(),
            _ => None,
        };
        let mut out = if let Some(uniform) = name.strip_prefix("u_") {
            let name = unspelled(uniform);
            // 分からない番号は、一番後ろの要素まで読みうる。
            let last = self.length(&name).saturating_sub(1);
            let at = known.map(|at| at.min(last)).absent(Absent::Unset, last);
            vec![Cell::input(Source::Uniform(name, at)); width]
        } else if name == crate::TEXTURE_MATRIX.0 {
            let last = crate::TEXTURE_MATRIX.1.saturating_sub(1);
            let at = known.map(|at| at.min(last)).absent(Absent::Unset, last);
            vec![Cell::input(Source::Uniform(name.as_bytes().to_vec(), at)); width]
        } else if let Some(varying) = passed(name) {
            vec![Cell::input(Source::Varying(varying.as_bytes().to_vec())); width]
        } else {
            let cells = self.env.get(&self.key(name)).cloned().absent(Absent::Unset, Vec::new());
            match known {
                Some(at) => (0..width).map(|lane| at_or(&cells, usize::from(at).saturating_mul(width).saturating_add(lane))).collect(),
                None => (0..width)
                    .map(|lane| {
                        let mut all = Cell { known: None, sources: Sources::new() };
                        for chunk in cells.chunks(width.max(1)) {
                            all.absorb(&at_or(chunk, lane).sources);
                        }
                        all
                    })
                    .collect(),
            }
        };
        for cell in &mut out {
            cell.absorb(&index.sources);
        }
        out
    }

    /// 左辺に値を書く。
    pub(super) fn store(&mut self, place: &Place, value: &[Cell]) {
        let width = usize::from(place.kind.components());
        let key = self.key(&place.name);
        let index = place.element.as_ref().map(|index| at_or(&self.value(index), 0));
        let mut cells = self.env.get(&key).cloned().absent(Absent::Unset, vec![Cell::constant(Known::Opaque); width]);
        let lanes: Vec<usize> = if place.picked.is_empty() { (0..width).collect() } else { place.picked.chars().map(lane).collect() };
        let elements = cells.len().checked_div(width).absent(Absent::DividedByZero, 1).max(1);
        let (chosen, sure): (Vec<usize>, bool) = match &index {
            None => (vec![0], true),
            Some(Cell { known: Some(Known::Int(at)), .. }) => (usize::try_from(*at).ok().into_iter().collect(), true),
            Some(_) => ((0..elements).collect(), false),
        };
        for element in chosen {
            for (from, &into) in lanes.iter().enumerate() {
                let mut new = at_or(value, from);
                new.absorb(&self.control);
                if let Some(index) = &index {
                    new.absorb(&index.sources);
                }
                if let Some(held) = cells.get_mut(element.saturating_mul(width).saturating_add(into)) {
                    *held = if sure { new } else { core::mem::take(held).joined(&new) };
                }
            }
        }
        self.env.insert(key, cells);
    }
}

/// 書き込み先の実引数の左辺。
pub(super) fn place(argument: &Expr) -> Option<Place> {
    let (whole, picked) = if let Node::Pick(one, letters) = &argument.node { (one.as_ref(), letters.clone()) } else { (argument, String::new()) };
    if let Node::Name(name) = &whole.node {
        Some(Place { picked, ..Place::whole(name.clone(), whole.kind) })
    } else if let Node::Element(name, index) = &whole.node {
        Some(Place { name: name.clone(), kind: whole.kind, element: Some(index.clone()), picked })
    } else {
        None
    }
}
