//! 描く先の面の要らない呼び出しを作る関数の道。作っているリストがあれば取っておく。

use super::View;
use crate::command::Command;
use crate::error::GlError;
use crate::maps::{MapName, Table};
use crate::order::Order;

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

    fn issue(&mut self, order: Order) {
        let Some((context, shared)) = self.current.as_mut() else { return };
        if let Some(order) = context.keep(order) {
            context.apply_order(shared, &order);
        }
    }
}
