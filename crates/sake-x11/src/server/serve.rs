//! 届いたバイトを接続の始めと要求に切り分けて、順に実行する。

use sake_num::{Absent, OrAbsent as _};

use super::{Client, Code, Fail, Gone, Phase, Server, Unsupported, extension, request, setup};
use crate::wire::Fields;

impl Server {
    /// `client` の届いた要求を、そろった順に実行する。
    pub(super) fn serve(&mut self, client: Client) -> Result<Result<(), Unsupported>, Gone> {
        loop {
            let held = self.grab.is_some_and(|grabber| grabber != client);
            let connection = self.clients.get_mut(&client).ok_or(Gone)?;
            if held {
                connection.held = true;
                return Ok(Ok(()));
            }
            match connection.phase {
                Phase::Greeting => match setup::read(&connection.pending) {
                    setup::Greeting::Partial => return Ok(Ok(())),
                    setup::Greeting::Unreadable => {
                        self.discard(client);
                        return Err(Gone);
                    }
                    setup::Greeting::Read { order, length } => {
                        connection.pending.drain(..length);
                        connection.phase = Phase::Open(order);
                        connection.outgoing.extend(setup::accept(order, client, self.screen));
                    }
                },
                Phase::Open(order) => {
                    let skipped = connection.discarding.min(connection.pending.len());
                    connection.pending.drain(..skipped);
                    connection.discarding = connection.discarding.saturating_sub(skipped);
                    let Some(&[opcode, data, first, second]) = connection.pending.first_chunk::<4>() else { return Ok(Ok(())) };
                    let units = order.u16([first, second]);
                    // 長さ 0 は、拡張を有効にした接続では、次の 4 バイトが長さ。
                    let long = units == 0 && connection.long_requests;
                    let (units, header) = if long {
                        let Some(&[_, _, _, _, a, b, c, d]) = connection.pending.first_chunk::<8>() else { return Ok(Ok(())) };
                        (order.u32([a, b, c, d]), 8_usize)
                    } else {
                        (u32::from(units), 4)
                    };
                    // 長さがヘッダより短ければ長さの誤りにして、ヘッダだけ捨てる。
                    let length = sake_num::host_len(units).saturating_mul(4).max(header);
                    let whole = sake_num::host_len(units).saturating_mul(4) >= header && units <= extension::LONGEST;
                    if whole && connection.pending.len() < length {
                        return Ok(Ok(()));
                    }
                    let taken = length.min(connection.pending.len());
                    let request: Vec<u8> = connection.pending.drain(..taken).collect();
                    connection.discarding = length.saturating_sub(taken);
                    connection.sequence = connection.sequence.wrapping_add(1);
                    let body = request.get(header..).absent(Absent::PastEnd, &[]);
                    let head = request::Head { opcode, data };
                    let done = if whole { self.request(client, head, Fields::new(order, body)) } else { Err(Fail::Error(Code::Length, 0)) };
                    match done {
                        Ok(()) => self.pick(client, opcode),
                        Err(Fail::Error(code, value)) => self.error(client, code, value, head),
                        Err(Fail::Unsupported(what)) => return Ok(Err(what)),
                    }
                }
            }
        }
    }
}
