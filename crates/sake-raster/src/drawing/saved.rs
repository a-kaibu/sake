//! [`Drawing`] の保存。

use std::rc::Rc;

use sake_save::{LoadError, Save};

use super::loan::Loan;
use super::{Drawing, Stroke};
use crate::geom::Size;

/// 保存する [`Drawing`]。溜めた命令は、いつ塗るかを選んでいるだけなので、塗った画素を書く。画素を貸している間の命令は、返される
/// 画素の上に塗るので、貸す前の画素と分けて書く。
#[derive(Save)]
pub(super) struct Painted {
    width: u16,
    height: u16,
    alpha: bool,
    /// 行の詰まった青・緑・赤・アルファの画素。
    pixels: Vec<u8>,
    /// 画素の貸し借り。
    loan: Loan,
    /// 貸している間に溜めた命令。
    later: Vec<Stroke>,
}

impl From<&Drawing> for Painted {
    fn from(drawing: &Drawing) -> Painted {
        let mut painted = drawing.clone();
        let later = match painted.loan {
            Loan::Kept => Vec::new(),
            Loan::Out | Loan::Covered => Rc::unwrap_or_clone(core::mem::take(&mut painted.strokes)),
        };
        Painted { width: drawing.width, height: drawing.height, alpha: drawing.alpha, pixels: painted.into_pixels(), loan: drawing.loan, later }
    }
}

/// 大きさに合わない画素を拒む。
impl TryFrom<Painted> for Drawing {
    type Error = LoadError;

    fn try_from(saved: Painted) -> Result<Drawing, LoadError> {
        let mut drawing = Drawing::new(Size { width: saved.width, height: saved.height }, saved.alpha);
        if saved.pixels.len() != drawing.bytes() {
            return Err(LoadError::Malformed);
        }
        drawing.base = Rc::new(saved.pixels);
        drawing.plain = None;
        drawing.loan = saved.loan;
        for stroke in saved.later {
            drawing.keep(stroke);
        }
        Ok(drawing)
    }
}
