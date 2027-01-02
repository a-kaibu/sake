//! GetSystemMetrics の測った値と、プロセスで一度だけの準備と、実行ファイルの版で変わる枠の太さ。

pub mod call;
pub mod era;
pub mod once;

use sake_winapi::error::WinError;

pub use self::call::{View, get_system_metrics, measured_metric};
pub use self::era::FrameEra;
pub use self::once::{FirstUse, Measured, MetricsOnce};

use crate::dde::calls::MetricsPreparation;
use crate::spi::{Once, Preparation};

/// GetSystemMetrics の番号の続き (`first` から `last`、両端を含む) の値と最後のエラー (`None` は変えない)。
#[derive(Clone, Copy, Debug)]
pub struct Metric {
    /// 初めの番号。
    pub first: i32,
    /// 終わりの番号。
    pub last: i32,
    /// 値。
    pub value: i32,
    /// 最後のエラー。
    pub error: Option<WinError>,
}

impl Preparation for MetricsOnce {
    fn called(&self) -> Once {
        MetricsOnce::called(*self)
    }

    fn sized(&self) -> Once {
        MetricsOnce::sized(*self)
    }

    fn done(&mut self, sized: bool) {
        MetricsOnce::done(self, sized);
    }
}

impl MetricsPreparation for MetricsOnce {
    fn first_instance(&mut self) {
        self.done(false);
    }
}

include!(concat!(env!("OUT_DIR"), "/metrics_table.rs"));
