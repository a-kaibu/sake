//! 処理器の問い合わせの関数の表。処理は [`sake_kernel32_core::processor::calls`]。

use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::step::Guest;
use sake_kernel32_core::processor::xstate::get_enabled_xstate_features;
use sake_kernel32_core::processor::calls::{
    Processors, USER_LIMIT, current_processor_number_ex, get_logical_processor_information, get_logical_processor_information_ex, get_native_system_info, get_system_info, highest_node_number, is_processor_feature_present, is_wow64_process, is_wow64_process2, large_page_minimum, node_processor_mask, node_processor_mask_ex, processor_group_count, processors_in_group, zero_without_changes,
};

/// 処理器の関数。
pub static APIS: [Api; 19] = [
    api!(Kernel32, "GetEnabledXStateFeatures", narrow pure(nothing) get_enabled_xstate_features),
    api!(Kernel32, "GetLargePageMinimum", pure(processors) large_page_minimum),
    api!(Kernel32, "IsProcessorFeaturePresent", pure(processors) is_processor_feature_present),
    api!(Kernel32, "GetSystemInfo", pure(processors) get_system_info),
    api!(Kernel32, "GetNativeSystemInfo", pure(processors) get_native_system_info),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "IsWow64Process", pure(processors) is_wow64_process) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "IsWow64Process2", pure(processors) is_wow64_process2) },
    api!(Kernel32, "GetActiveProcessorGroupCount", pure(processors) processor_group_count),
    api!(Kernel32, "GetMaximumProcessorGroupCount", pure(processors) processor_group_count),
    api!(Kernel32, "GetActiveProcessorCount", pure(processors) processors_in_group),
    api!(Kernel32, "GetMaximumProcessorCount", pure(processors) processors_in_group),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetCurrentProcessorNumber", pure(processors) zero_without_changes) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetCurrentProcessorNumberEx", pure(processors) current_processor_number_ex) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNumaHighestNodeNumber", pure(processors) highest_node_number) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNumaNodeProcessorMask", pure(processors) node_processor_mask) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNumaNodeProcessorMaskEx", pure(processors) node_processor_mask_ex) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "FlushProcessWriteBuffers", pure(processors) zero_without_changes) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetLogicalProcessorInformation", pure(processors) get_logical_processor_information) },
    api!(Kernel32, "GetLogicalProcessorInformationEx", pure(processors) get_logical_processor_information_ex),
];

const _: () = assert!(USER_LIMIT == sake::win::kernel32::vm::USER_LIMIT && sake_kernel32_core::processor::MASK == sake::win::kernel32::affinity::PROCESSORS);

/// 処理器の関数の借りる状態。
fn processors<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Processors<'a> {
    let process = ctx.process();
    let word = needs::word(ctx);
    let (_, core, env) = ctx.parts();
    Processors { handles: &core.handles, guest: Guest::new(env, process), word }
}

const fn nothing(_: &mut Ctx<'_, '_, Kernel32>) {}
