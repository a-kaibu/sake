//! 例外を起こす関数と巻き戻す関数の表。中身は [`sake_kernel32_core::exception::raising`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::seh::raising;
use sake_kernel32_core::exception::raising::{RaiseException, RtlUnwind};
use sake_kernel32_core::thread::leaving::Leaves;

use crate::leaving::{Leavings, nothing};

pub mod context;

/// 例外の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "RaiseException", narrow step(raising, via Leavings) Leaves<RaiseException>),
    api!(Kernel32, "RtlUnwind", narrow step(nothing, via Leavings) Leaves<RtlUnwind>),
];
