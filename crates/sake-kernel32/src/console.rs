//! コンソールの制御の関数の行 ([`sake_kernel32_core::console::control`])。

use sake::win::api::{Api, api};
use sake::win::kernel32::console_control::{titled, get_console_title_a, get_console_title_w, set_console_title_a, set_console_title_w, attached, get_console_cp, get_console_output_cp, get_oem_cp, set_console_cp, set_console_ctrl_handler, set_console_output_cp};

/// コンソールの制御の関数。
pub static APIS: [Api; 10] = [
    api!(Kernel32, "SetConsoleCtrlHandler", pure(attached) set_console_ctrl_handler),
    api!(Kernel32, "GetConsoleTitleA", narrow pure(titled) get_console_title_a),
    api!(Kernel32, "GetConsoleTitleW", narrow pure(titled) get_console_title_w),
    api!(Kernel32, "SetConsoleTitleA", narrow pure(titled) set_console_title_a),
    api!(Kernel32, "SetConsoleTitleW", narrow pure(titled) set_console_title_w),
    api!(Kernel32, "GetConsoleCP", narrow pure(attached) get_console_cp),
    api!(Kernel32, "GetConsoleOutputCP", pure(attached) get_console_output_cp),
    api!(Kernel32, "SetConsoleCP", narrow pure(attached) set_console_cp),
    api!(Kernel32, "SetConsoleOutputCP", narrow pure(attached) set_console_output_cp),
    api!(Kernel32, "GetOEMCP", pure(attached) get_oem_cp),
];
