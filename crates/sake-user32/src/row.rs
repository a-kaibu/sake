//! user32 の表の行の作り方。

/// user32 の関数の表の一行 ([`sake::win::api::api`])。処理の前に、プロセスで一度だけの準備の観測を、その行の [`frame::FirstUse`] で進める。
/// 四つ目に書かなければ、測っていない関数 ([`frame::FirstUse::UNMEASURED`])。
macro_rules! row {
    ($dll:ident, $name:literal, pure($view:expr) $handler:expr) => {
        row!($dll, $name, pure($view) $handler, $crate::frame::FirstUse::UNMEASURED)
    };
    ($dll:ident, $name:literal, pure($view:expr) $handler:expr, $first:expr) => {{
        const ROW: ::sake::win::api::Api = ::sake::win::api::api!($dll, $name, pure($view) $handler);
        ::sake::win::api::Api {
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                $crate::saw(loans, win, $first)?;
                (ROW.call.0)(loans, win, env, call)
            }),
            ..ROW
        }
    }};
    ($dll:ident, $name:literal, pure($view:expr) $handler:expr, $first:expr, loads $deed:ident) => {
        ::sake::win::api::Api { deeds: ::sake::win::companions::deeds!($deed), ..row!($dll, $name, pure($view) $handler, $first) }
    };
    ($dll:ident, $name:literal, narrow step($view:expr) $operation:ty, $first:expr, loads $deed:ident) => {
        ::sake::win::api::Api { deeds: ::sake::win::companions::deeds!($deed), ..row!($dll, $name, narrow step($view) $operation, $first) }
    };
    ($dll:ident, $name:literal, narrow step($view:expr) $operation:ty, $first:expr) => {{
        const ROW: ::sake::win::api::Api = ::sake::win::api::api!($dll, $name, narrow step($view) $operation);
        ::sake::win::api::Api {
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                $crate::saw(loans, win, $first)?;
                (ROW.call.0)(loans, win, env, call)
            }),
            ..ROW
        }
    }};
    ($dll:ident, $name:literal, narrow pure($view:expr) $handler:expr, $first:expr) => {
        ::sake::win::api::Api { widths: ::sake::win::api::Widths::Narrow, classes: &[], ..row!($dll, $name, pure($view) $handler, $first) }
    };
    ($dll:ident, $name:literal, narrow pure($view:expr) $handler:expr, $first:expr, loads $deed:ident) => {
        ::sake::win::api::Api { deeds: ::sake::win::companions::deeds!($deed), ..row!($dll, $name, narrow pure($view) $handler, $first) }
    };
    ($dll:ident, $name:literal, step($view:expr) $operation:ty) => {
        row!($dll, $name, step($view) $operation, $crate::frame::FirstUse::UNMEASURED)
    };
    ($dll:ident, $name:literal, step($view:expr) $operation:ty, $first:expr) => {{
        const ROW: ::sake::win::api::Api = ::sake::win::api::api!($dll, $name, step($view) $operation);
        ::sake::win::api::Api {
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                $crate::saw(loans, win, $first)?;
                (ROW.call.0)(loans, win, env, call)
            }),
            ..ROW
        }
    }};
    ($dll:ident, $name:literal, step($view:expr) $operation:ty, $first:expr, loads $deed:ident) => {
        ::sake::win::api::Api { deeds: ::sake::win::companions::deeds!($deed), ..row!($dll, $name, step($view) $operation, $first) }
    };
    ($dll:ident, $name:literal, portable $handler:expr $(, loads $deed:ident)?) => {
        row!($dll, $name, portable $handler, $crate::frame::FirstUse::UNMEASURED $(, loads $deed)?)
    };
    ($dll:ident, $name:literal, portable $handler:expr, $first:expr $(, loads $deed:ident)?) => {
        ::sake::win::api::Api {
            module: ::sake::win::api::Dll::$dll,
            name: $name,
            args: ::sake::win::portable::args_of(&$handler),
            wide_args: ::sake::win::portable::wide_args_of(&$handler),
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                $crate::saw(loans, win, $first)?;
                ::sake::win::portable::dispatch($handler, loans, (win, env), call)
            }),
            deeds: ::sake::win::companions::deeds!($($deed)?),
            widths: ::sake::win::api::Widths::Both,
            classes: ::sake::win::portable::classes_of(&$handler),
            resume: ::sake::win::step::Resumer::NONE,
        }
    };
    ($dll:ident, $name:literal, address_answer pure($view:expr) $handler:expr) => {
        ::sake::win::api::Api { widths: ::sake::win::api::Widths::BothAddressAnswer, ..row!($dll, $name, pure($view) $handler) }
    };
    ($dll:ident, $name:literal, address_answer $handler:expr) => {
        ::sake::win::api::Api { widths: ::sake::win::api::Widths::BothAddressAnswer, ..row!($dll, $name, portable $handler) }
    };
    ($dll:ident, $name:literal, wide step($view:expr) $operation:ty) => {
        row!($dll, $name, wide step($view) $operation, $crate::frame::FirstUse::UNMEASURED)
    };
    ($dll:ident, $name:literal, wide step($view:expr) $operation:ty, $first:expr) => {
        ::sake::win::api::Api { widths: ::sake::win::api::Widths::Wide, ..row!($dll, $name, step($view) $operation, $first) }
    };
    ($dll:ident, $name:literal, wide $handler:expr) => {
        ::sake::win::api::Api { widths: ::sake::win::api::Widths::Wide, ..row!($dll, $name, portable $handler) }
    };
    ($dll:ident, $name:literal, wide $handler:expr, $first:expr) => {
        ::sake::win::api::Api { widths: ::sake::win::api::Widths::Wide, ..row!($dll, $name, portable $handler, $first) }
    };
    ($dll:ident, $name:literal, $handler:expr $(, loads $deed:ident)?) => {
        row!($dll, $name, $handler, $crate::frame::FirstUse::UNMEASURED $(, loads $deed)?)
    };
    ($dll:ident, $name:literal, $handler:expr, $first:expr $(, loads $deed:ident)?) => {
        ::sake::win::api::Api {
            module: ::sake::win::api::Dll::$dll,
            name: $name,
            args: ::sake::win::ctx::args_of(&$handler),
            wide_args: ::sake::win::ctx::args_of(&$handler),
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                $crate::saw(loans, win, $first)?;
                ::sake::win::ctx::dispatch($handler, loans, (win, env), call)
            }),
            deeds: ::sake::win::companions::deeds!($($deed)?),
            widths: ::sake::win::api::Widths::Narrow,
            classes: &[],
            resume: ::sake::win::step::Resumer::NONE,
        }
    };
}
