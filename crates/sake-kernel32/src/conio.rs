//! コンソールの画面と入力の関数の表。処理は [`sake_kernel32_core::console::calls`]。

use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::console_control::records;
use sake_kernel32_core::console::input::{fill_console_output, peek_console_input, read_console_input, write_console_input};
use sake_kernel32_core::console::calls::{
    Consoled, query_screen, change_screen, move_cursor, flush_input, write_screen, read_input,
};

/// 関数の表。
pub static APIS: [Api; 22] = [
    api!(Kernel32, "ReadConsoleInputA", narrow pure(records) read_console_input),
    api!(Kernel32, "ReadConsoleInputW", narrow pure(records) read_console_input),
    api!(Kernel32, "PeekConsoleInputA", narrow pure(records) peek_console_input),
    api!(Kernel32, "PeekConsoleInputW", narrow pure(records) peek_console_input),
    api!(Kernel32, "WriteConsoleInputA", narrow pure(records) write_console_input),
    api!(Kernel32, "WriteConsoleInputW", narrow pure(records) write_console_input),
    api!(Kernel32, "FillConsoleOutputCharacterA", narrow pure(records) fill_console_output),
    api!(Kernel32, "FillConsoleOutputCharacterW", narrow pure(records) fill_console_output),
    api!(Kernel32, "FillConsoleOutputAttribute", narrow pure(records) fill_console_output),
    api!(Kernel32, "GetConsoleCursorInfo", narrow pure(consoled) query_screen),
    api!(Kernel32, "SetConsoleCursorInfo", narrow pure(consoled) query_screen),
    api!(Kernel32, "GetConsoleMode", pure(consoled) query_screen),
    api!(Kernel32, "SetConsoleMode", pure(consoled) change_screen),
    api!(Kernel32, "GetConsoleScreenBufferInfo", pure(consoled) query_screen),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "SetConsoleTextAttribute", pure(consoled) change_screen) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "SetConsoleCursorPosition", pure(consoled) move_cursor) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNumberOfConsoleInputEvents", pure(consoled) query_screen) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "FlushConsoleInputBuffer", pure(consoled) flush_input) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "WriteConsoleA", pure(consoled) write_screen) },
    api!(Kernel32, "WriteConsoleW", pure(consoled) write_screen),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "ReadConsoleA", pure(consoled) read_input) },
    api!(Kernel32, "ReadConsoleW", pure(consoled) read_input),
];

/// コンソールの関数の借りる状態。
const fn consoled<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> Consoled<'a> {
    Consoled { handles: &ctx.core().handles }
}
