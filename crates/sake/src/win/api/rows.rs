//! 関数の表の行を書く形。

/// 表の一行を作る。
///
/// 引数の数は処理の関数の引数の配列の長さから決める (表に数を書かない)。呼ぶと Windows が DLL を読み込む関数の行は、終わりに `loads <動作>`
/// を書く ([`crate::win::companions::Deed`]。docs/measured/psapi.md)。32bit からしか呼べない DLL の切り出した処理は `narrow pure(..)` と `narrow step(..)`。葉の DLL にも頼む処理は
/// `step(ビュー, via 運び手)` ([`crate::win::step::Port`])。ビューの作った値を書き換えながら貸す処理は `pure(mut ビュー)` と `step(mut ビュー)`。user32 の行は、user32 の crate の `row` で作る。
#[macro_export]
macro_rules! api {
    ($dll:ident, $name:literal, pure(mut $view:expr) $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::step::args_of($handler),
            wide_args: $crate::win::step::wide_args_of($handler),
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::plain(|ctx, args| $handler(&mut $view(ctx), args), loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: $crate::win::step::classes_of($handler),
            resume: $crate::win::step::Resumer::NONE,
        }
    };
    ($dll:ident, $name:literal, pure($view:expr) $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::step::args_of($handler),
            wide_args: $crate::win::step::wide_args_of($handler),
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::plain(|ctx, args| $handler($view(ctx), args), loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: $crate::win::step::classes_of($handler),
            resume: $crate::win::step::Resumer::NONE,
        }
    };
    ($dll:ident, $name:literal, step(mut $view:expr) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::ARGS,
            wide_args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::WIDE_ARGS,
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin_lent::<_, $operation>(|ctx, args| <$operation as $crate::win::step::Operation>::start(&mut $view(ctx), args), |ctx, next, reply| <$operation as $crate::win::step::Operation>::resume(&mut $view(ctx), next, reply), loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::CLASSES,
            resume: $crate::win::step::Resumer::new(|loans, process, at, resume, arrived| $crate::win::step::proceed_lent::<_, $operation>(|ctx, next, reply| <$operation as $crate::win::step::Operation>::resume(&mut $view(ctx), next, reply), loans, process, at, resume, arrived), $crate::win::step::Kept::read::<<$operation as $crate::win::step::Operation>::Next>),
        }
    };
    ($dll:ident, $name:literal, step($view:expr) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::ARGS,
            wide_args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::WIDE_ARGS,
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin::<_, $operation>($view, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::CLASSES,
            resume: $crate::win::step::Resumer::new(|loans, process, at, resume, arrived| $crate::win::step::proceed::<_, $operation>($view, loans, process, at, resume, arrived), $crate::win::step::Kept::read::<<$operation as $crate::win::step::Operation>::Next>),
        }
    };
    ($dll:ident, $name:literal, step($view:expr, via $port:ty) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::ARGS,
            wide_args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::WIDE_ARGS,
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin_ported::<_, $operation, $port>($view, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::CLASSES,
            resume: $crate::win::step::Resumer::new(|loans, process, at, resume, arrived| $crate::win::step::proceed_ported::<_, $operation, $port>($view, loans, process, at, resume, arrived), $crate::win::step::Kept::read::<<$operation as $crate::win::step::Operation>::Next>),
        }
    };
    ($dll:ident, $name:literal, narrow step($view:expr, via $port:ty) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::Narrow, classes: &[], ..$crate::win::api::api!($dll, $name, step($view, via $port) $operation $(, loads $deed)?) }
    };
    ($dll:ident, $name:literal, cdecl step($view:expr) $operation:ty) => {
        $crate::win::api::Api {
            args: 0,
            wide_args: 0,
            widths: $crate::win::api::Widths::Narrow,
            classes: &[],
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin_stacked::<_, $operation>($view, loans, (win, env), call)),
            ..$crate::win::api::api!($dll, $name, step($view) $operation)
        }
    };
    ($dll:ident, $name:literal, cdecl portable step($view:expr) $operation:ty) => {
        $crate::win::api::Api {
            args: 0,
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin_stacked::<_, $operation>($view, loans, (win, env), call)),
            ..$crate::win::api::api!($dll, $name, step($view) $operation)
        }
    };
    ($dll:ident, $name:literal, portable $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::portable::args_of(&$handler),
            wide_args: $crate::win::portable::wide_args_of(&$handler),
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::portable::dispatch($handler, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: $crate::win::portable::classes_of(&$handler),
            resume: $crate::win::step::Resumer::NONE,
        }
    };
    ($dll:ident, $name:literal, address_answer pure($($view:tt)+) $($handler:tt)+) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::BothAddressAnswer, ..$crate::win::api::api!($dll, $name, pure($($view)+) $($handler)+) }
    };
    ($dll:ident, $name:literal, address_answer step($view:expr) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::BothAddressAnswer, ..$crate::win::api::api!($dll, $name, step($view) $operation $(, loads $deed)?) }
    };
    ($dll:ident, $name:literal, address_answer $handler:expr $(, loads $deed:ident)?) => { $crate::win::api::Api { widths: $crate::win::api::Widths::BothAddressAnswer, ..$crate::win::api::api!($dll, $name, portable $handler $(, loads $deed)?) } };
    ($dll:ident, $name:literal, wide pure($view:expr) $handler:expr) => { $crate::win::api::Api { widths: $crate::win::api::Widths::Wide, ..$crate::win::api::api!($dll, $name, pure($view) $handler) } };
    ($dll:ident, $name:literal, wide $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::Wide, ..$crate::win::api::api!($dll, $name, portable $handler $(, loads $deed)?) }
    };
    ($dll:ident, $name:literal, narrow $form:ident($($view:tt)+) $($handler:tt)+) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::Narrow, classes: &[], ..$crate::win::api::api!($dll, $name, $form($($view)+) $($handler)+) }
    };
    ($dll:ident, $name:literal, $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::ctx::args_of(&$handler),
            wide_args: $crate::win::ctx::args_of(&$handler),
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::ctx::dispatch($handler, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Narrow,
            classes: &[],
            resume: $crate::win::step::Resumer::NONE,
        }
    };
}
pub use api;
