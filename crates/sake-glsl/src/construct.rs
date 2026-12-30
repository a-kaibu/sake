//! 型の組み立て。

use crate::Refused;
use crate::kind::Kind;
use crate::parse::Parser;
use crate::prelude;
use crate::tokens::Version;
use crate::tree::{Expr, Node};

/// 成分の余る引数の並びを、最後の引数の初めの成分で `wanted` 個にする。丸ごと使わない引数があれば誤り。
fn cut(mut parts: Vec<Expr>, total: usize, wanted: usize) -> Result<Vec<Expr>, Refused> {
    let last = parts.pop().ok_or(Refused::Invalid)?;
    let before = total.saturating_sub(usize::from(last.kind.components()));
    let used = wanted.checked_sub(before).filter(|&used| used > 0).ok_or(Refused::Invalid)?;
    let kind = Kind::sized(last.kind, used).ok_or(Refused::Invalid)?;
    let letters = "xyzw".chars().take(used).collect();
    parts.push(Expr { node: Node::Pick(Box::new(last), letters), kind });
    Ok(parts)
}

impl Parser {
    /// 型の組み立て。`(` の前まで読んである。
    pub(crate) fn build(&mut self, kind: Kind, depth: u8) -> Result<Expr, Refused> {
        let parts = self.arguments(depth)?;
        if parts.is_empty() {
            return Err(Refused::Invalid);
        }
        if let Some(order) = kind.order() {
            return self.matrix(kind, order, parts);
        }
        let total = parts.iter().fold(0_usize, |sum, part| sum.saturating_add(usize::from(part.kind.components())));
        let plain = parts.iter().all(|part| part.kind.order().is_none());
        // 一つの値はベクトルの全ての成分になる。
        let spread = parts.len() == 1 && total == 1;
        let wanted = usize::from(kind.components());
        if !plain {
            Err(Refused::Type)
        } else if spread || total == wanted {
            Ok(Expr { node: Node::Build(parts), kind })
        } else if total < wanted {
            Err(Refused::Invalid)
        } else {
            cut(parts, total, wanted).map(|parts| Expr { node: Node::Build(parts), kind })
        }
    }

    /// 行列の組み立て。一つの数は対角、行列は大きさを変えた写し (1.20 から)、他は列の順に成分を並べる。
    fn matrix(&self, kind: Kind, order: u8, parts: Vec<Expr>) -> Result<Expr, Refused> {
        let lone = parts.len() == 1;
        if let Some(from) = parts.iter().find_map(|part| part.kind.order()) {
            // 行列の引数は、他の引数と並べられない。
            return match parts.into_iter().next() {
                Some(part) if lone && self.version == Version::V120 => Ok(Expr { node: Node::Call(prelude::resized(from, order), vec![part]), kind }),
                _ => Err(Refused::Invalid),
            };
        }
        let total = parts.iter().fold(0_usize, |sum, part| sum.saturating_add(usize::from(part.kind.components())));
        match parts.as_slice() {
            [one] if total == 1 => Ok(Expr { node: Node::Call(prelude::diagonal(order), vec![one.clone()]), kind }),
            _ if total == usize::from(kind.components()) => Ok(Expr { node: Node::Columns(parts), kind }),
            _ if total < usize::from(kind.components()) => Err(Refused::Invalid),
            _ => Err(Refused::Type),
        }
    }
}
