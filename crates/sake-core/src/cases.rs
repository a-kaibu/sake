//! 扱わない使い方の列挙の作り方。

/// DLL ごとの扱わない使い方の列挙を作る。列挙子は `名前 = "説明"` と書く。
#[macro_export]
macro_rules! cases {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $(
                #[doc = $text]
                $variant,
            )*
        }

        impl $name {
            /// 列挙子の説明の文。
            #[must_use]
            pub const fn text(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)*
                }
            }

            /// 列挙子の名前。
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant),)*
                }
            }
        }

        impl core::fmt::Debug for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}::{}「{}」", stringify!($name), self.name(), self.text())
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str(self.text())
            }
        }

        impl core::error::Error for $name {}

        impl From<$name> for $crate::end::Case {
            fn from(case: $name) -> Self {
                Self::new(stringify!($name), case.name(), case.text())
            }
        }
    };
}
