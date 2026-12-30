//! 計測の印 (D3DPERF_*) と DebugSetMute の表。処理は [`sake_d3d9_core::d3d9::perf`]。

use super::made::marking;
use sake::win::api::{Api, api};
use sake_d3d9_core::d3d9::perf::{begin_event, debug_set_mute, end_event, get_status, query_repeat_frame, set_mark, set_options};

/// 計測の印の関数。
pub static APIS: [Api; 8] = [
    api!(D3d9, "D3DPERF_BeginEvent", narrow pure(marking) begin_event),
    api!(D3d9, "D3DPERF_EndEvent", narrow pure(marking) end_event),
    api!(D3d9, "D3DPERF_GetStatus", narrow pure(marking) get_status),
    api!(D3d9, "D3DPERF_QueryRepeatFrame", narrow pure(marking) query_repeat_frame),
    api!(D3d9, "D3DPERF_SetMarker", narrow pure(marking) set_mark),
    api!(D3d9, "D3DPERF_SetOptions", narrow pure(marking) set_options),
    api!(D3d9, "D3DPERF_SetRegion", narrow pure(marking) set_mark),
    api!(D3d9, "DebugSetMute", narrow pure(marking) debug_set_mute),
];
