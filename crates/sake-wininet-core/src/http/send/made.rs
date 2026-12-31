//! ハンドルを作る関数を、知らせを呼ぶ形 ([`super::Told`]) にする。

use sake_save::Save;
use sake_winapi::step::{Halt, Operation, Step};

use super::{NetAsk, Sending};
use crate::http::handles::{self, ConnectArgs, RequestArgs};
use crate::http::{Wire, case};
use crate::WininetCase;

/// ハンドルを作る関数の続きは無い。
#[derive(Clone, Copy, Debug, Save)]
pub struct Made;

macro_rules! making {
    ($(#[$doc:meta] $name:ident($args:ty) = $function:path;)*) => {$(
        #[$doc]
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Sending<'a>;
            type Ask = NetAsk;
            type Next = Made;

            fn start(state: Sending<'_>, args: $args) -> Result<Step<NetAsk, Made>, Halt> {
                let wire = Wire { guest: state.wire.guest, handles: state.wire.handles };
                Ok(Step::Done($function(wire, args)?))
            }

            fn resume(_: Sending<'_>, _: Made, (): ()) -> Result<Step<NetAsk, Made>, Halt> {
                Err(case(WininetCase::UnmeasuredSend))
            }
        }
    )*};
}

making! {
    /// `InternetConnectA`。
    ConnectA(ConnectArgs) = handles::connect_a;
    /// `InternetConnectW`。
    ConnectW(ConnectArgs) = handles::connect_w;
    /// `HttpOpenRequestA`。
    OpenRequestA(RequestArgs) = handles::open_request_a;
    /// `HttpOpenRequestW`。
    OpenRequestW(RequestArgs) = handles::open_request_w;
}
