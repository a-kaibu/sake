//! 行う呼び出しの並び。一つだけの呼び出しは、置き場を確保せずにそのまま持つ。

use std::rc::Rc;

use sake_save::Save;

use crate::order::Order;

/// 呼び出しの並びと、次の番目。
#[derive(Clone, Debug, Save)]
pub(super) enum Level {
    /// 一つだけの呼び出し (行えば空)。
    Once(Option<Order>),
    /// 続けて行う呼び出し。
    Run {
        orders: Rc<[Order]>,
        at: u32,
        /// 呼んだリストか (終えたら戻る)。
        list: bool,
    },
}

impl Level {
    /// 呼んだリストでない並び `orders`。
    pub(super) const fn run(orders: Rc<[Order]>) -> Level {
        Level::Run { orders, at: 0, list: false }
    }

    /// 呼んだリストの並び `orders`。
    pub(super) const fn list(orders: Rc<[Order]>) -> Level {
        Level::Run { orders, at: 0, list: true }
    }

    /// 終えたらリストから戻るか。
    pub(super) const fn leaves_list(&self) -> bool {
        matches!(self, Level::Run { list: true, .. })
    }

    /// 次に行う呼び出し。
    pub(super) fn next(&mut self) -> Option<Order> {
        match self {
            Level::Once(order) => order.take(),
            Level::Run { orders, at, .. } => {
                let order = orders.get(crate::number::index(*at))?.clone();
                *at = at.saturating_add(1);
                Some(order)
            }
        }
    }
}
