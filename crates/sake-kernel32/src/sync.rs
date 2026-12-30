//! クリティカルセクションの関数の表の行。処理は [`sake_kernel32_core::critical::calls`]。

use sake::win::api::{Api, Widths, api};
use sake::win::kernel32::sync::critical;
use sake_kernel32_core::critical::calls::{
    delete_critical_section, initialize_critical_section, initialize_critical_section_and_spin_count, initialize_critical_section_ex, set_critical_section_spin_count,
};

/// クリティカルセクションの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "InitializeCriticalSection", pure(critical) initialize_critical_section),
    api!(Kernel32, "InitializeCriticalSectionAndSpinCount", pure(critical) initialize_critical_section_and_spin_count),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "SetCriticalSectionSpinCount", pure(critical) set_critical_section_spin_count) },
    api!(Kernel32, "InitializeCriticalSectionEx", pure(critical) initialize_critical_section_ex),
    api!(Kernel32, "DeleteCriticalSection", pure(critical) delete_critical_section),
];
