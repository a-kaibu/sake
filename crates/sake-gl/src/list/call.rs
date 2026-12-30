//! glCallLists。名前は呼び出したときにゲストのメモリから読む。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::Halt;

use super::NameKind;
use crate::buffer::Listing;
use crate::error::GlError;
use crate::order::Order;
use crate::order::perform::Makes;
use crate::view::View;

/// `glCallLists(n, type, lists)`。負の数は GL_INVALID_VALUE、知らない型は GL_INVALID_ENUM。数が 0 なら何も行わない。
#[derive(Debug)]
pub struct CallLists;

impl Makes for CallLists {
    type Args = (GlInt, GlEnum, Va);

    fn make(mut state: View<'_>, (GlInt(count), GlEnum(kind), from): Self::Args) -> Result<Option<Order>, Halt> {
        if count == 0 {
            return Ok(None);
        }
        let given = u32::try_from(count).map_err(|_| GlError::InvalidValue).and_then(|count| Ok((count, NameKind::new(kind).ok_or(GlError::InvalidEnum)?)));
        let (count, kind) = match given {
            Ok(given) => given,
            Err(error) => {
                state.bad_calls(error);
                return Ok(None);
            }
        };
        if state.current.is_none() {
            return Ok(None);
        }
        let bytes = state.listed(from, Listing { count, size: kind.size() })?;
        Ok(Some(Order::Calls(Ok(kind.names(&bytes)))))
    }
}
