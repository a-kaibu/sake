//! 描く先の面の要らない呼び出しを作る関数の道。作っているリストがあれば取っておく。

use sake_winapi::step::Halt;

use super::View;
use crate::command::Command;
use crate::context::Context;
use crate::error::GlError;
use crate::maps::{MapName, Table};
use crate::order::Order;
use crate::shader::uniforms::Put;

impl View<'_> {
    /// 状態を変える呼び出し。GDI Generic は、2.x で足された値を知らない。
    pub(crate) fn set(&mut self, command: Command) {
        let generic = self.current.as_ref().is_some_and(|(context, _)| !context.groups.exact);
        self.issue(if generic && command.is_modern() { Order::Raise(GlError::InvalidEnum) } else { Order::Set(command) });
    }

    /// 画素の値の表を置き換える呼び出し。
    pub(crate) fn fill(&mut self, name: MapName, table: Table) {
        self.issue(Order::PixelMap(name, table));
    }

    /// 値を読む前に分かった誤り。
    pub(crate) fn raise(&mut self, error: GlError) {
        self.issue(Order::Raise(error));
    }

    /// 行うときに glBegin と glEnd の外かを確かめてから残す誤り。
    pub(crate) fn refuse(&mut self, error: GlError) {
        self.issue(Order::Refuse(error));
    }

    /// 使うプログラムを替える呼び出し。
    pub(crate) fn use_program(&mut self, name: u32) {
        self.issue(Order::UseProgram(name));
    }

    /// 一様変数に値を置く呼び出し。
    pub(crate) fn put_uniform(&mut self, put: Put) {
        self.issue(Order::Uniform(put));
    }

    /// テクスチャの残しやすさを置く呼び出し。
    pub(crate) fn prioritize(&mut self, names: Vec<u32>, priorities: Vec<f32>) {
        self.issue(Order::Prioritize(names, priorities));
    }

    /// 値を読む前に引数を `check` で確かめる。リストを作っている間の誤りは、リストに取っておく。描く呼び出しの前にも使うので、今の色は往復させない。
    pub(crate) fn taken<T>(&mut self, check: impl FnOnce(&Context) -> Result<T, GlError>) -> Option<T> {
        let (context, _) = self.current.as_mut()?;
        let making = context.draft.is_some();
        match if making { check(context) } else { context.outside().and_then(|()| check(context)) } {
            Ok(value) => Some(value),
            Err(error) => {
                if making {
                    self.raise(error);
                } else {
                    context.record(error);
                }
                None
            }
        }
    }

    /// リストを呼ぶ引数の誤り。
    pub(crate) fn bad_calls(&mut self, error: GlError) {
        self.issue(Order::Calls(Err(error)));
    }

    /// 画像を受け取る呼び出し。
    pub(crate) fn issue_image(&mut self, order: Order) -> Result<(), Halt> {
        let Some((context, shared)) = self.current.as_mut() else { return Ok(()) };
        match context.keep(order) {
            Some(order) => context.apply_image(shared, &order),
            None => Ok(()),
        }
    }

    fn issue(&mut self, order: Order) {
        let Some((context, shared)) = self.current.as_mut() else { return };
        if let Some(order) = context.keep(order) {
            context.apply_order(shared, &order);
        }
    }
}
