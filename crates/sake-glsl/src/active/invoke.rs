//! 利用者の関数の呼び出し。

use sake_num::{Absent, OrAbsent as _};
use crate::expression::spelled;
use crate::functions::mangled;
use crate::lower::GIVEN;
use crate::tree::{Expr, Passing};

use super::memory::place;
use super::run::{Env, Machine, met};
use super::value::{Cell, Known};

impl Machine<'_> {
    /// 利用者の関数の呼び出し。
    pub(super) fn invoke(&mut self, called: &str, arguments: &[Expr], written: &[bool]) -> bool {
        let shader = self.shader;
        let found = shader.functions.iter().enumerate().find(|(at, function)| mangled(*at, &function.name) == called);
        let Some((_, function)) = found else {
            self.doubt = true;
            return true;
        };
        let Some(body) = &function.body else {
            self.doubt = true;
            return true;
        };
        // 答えを置く引数は、宣言の引数の後ろ。
        let mut names: Vec<(String, bool, bool)> = function
            .params
            .iter()
            .enumerate()
            .map(|(at, param)| (spelled("l_", &param.variable.name), param.passing != Passing::Out, written.get(at) == Some(&true)))
            .collect();
        if function.result.is_some() {
            names.push((GIVEN.to_owned(), false, true));
        }
        let values: Vec<Vec<Cell>> = arguments.iter().map(|argument| self.value(argument)).collect();
        let caller = self.frame;
        self.frame = self.steps.saturating_add(1);
        for ((name, taken, _), value) in names.iter().zip(&values) {
            let cells = if *taken { value.clone() } else { value.iter().map(|_| Cell::constant(Known::Opaque)).collect() };
            self.declare(name, cells);
        }
        let held = self.control.clone();
        let returned = self.exits.returned.take();
        let alive = self.run(body, true);
        let end = alive.then(|| core::mem::take(&mut self.env));
        let end = met(end, self.exits.returned.take());
        self.exits.returned = returned;
        self.control = held;
        let alive = end.is_some();
        self.env = end.absent(Absent::NotFound, Env::new());
        let results: Vec<Vec<Cell>> = names.iter().map(|(name, ..)| self.env.get(&self.key(name)).cloned().into_iter().flatten().collect()).collect();
        self.frame = caller;
        for (((_, _, back), result), argument) in names.iter().zip(results).zip(arguments) {
            if *back && alive {
                match place(argument) {
                    Some(place) => self.store(&place, &result),
                    None => self.doubt = true,
                }
            }
        }
        alive
    }
}
