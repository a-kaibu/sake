//! ファイバーの関数の表。中身は [`sake_kernel32_core::thread::fiber`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::fiber::{fibered, records};
use sake_kernel32_core::thread::fiber::calls::{convert_fiber_to_thread, convert_thread_to_fiber, convert_thread_to_fiber_ex, create_fiber, create_fiber_ex, is_thread_a_fiber};
use sake_kernel32_core::thread::fiber::deleting::DeleteFiber;
use sake_kernel32_core::thread::leaving::{Leaves, SwitchToFiber};

use crate::leaving::{Leavings, nothing};

/// ファイバーの関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "ConvertThreadToFiber", narrow pure(fibered) convert_thread_to_fiber::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "ConvertThreadToFiberEx", narrow pure(fibered) convert_thread_to_fiber_ex::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "ConvertFiberToThread", narrow pure(fibered) convert_fiber_to_thread::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "CreateFiber", narrow pure(fibered) create_fiber::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "CreateFiberEx", narrow pure(fibered) create_fiber_ex::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "DeleteFiber", narrow step(records, via Leavings) DeleteFiber),
    api!(Kernel32, "SwitchToFiber", narrow step(nothing, via Leavings) Leaves<SwitchToFiber>),
    api!(Kernel32, "IsThreadAFiber", narrow pure(fibered) is_thread_a_fiber::<Ctx<'_, '_, Kernel32>>),
];
