//! `/proc/sys/kernel` の System V IPC の上限。

use sake_files::IpcLimit;
use sake_linux_core::ipc::{msg, sem, shm};

/// `limit` の設定の中身。
pub(super) fn setting(limit: IpcLimit) -> Vec<u8> {
    let line = match limit {
        IpcLimit::MessageQueues => msg::MOST_QUEUES.to_string(),
        IpcLimit::MessageBytes => msg::LARGEST.to_string(),
        IpcLimit::QueueBytes => msg::CAPACITY.to_string(),
        IpcLimit::Segments => shm::MOST_SEGMENTS.to_string(),
        IpcLimit::SegmentBytes | IpcLimit::SegmentPages => shm::LARGEST.to_string(),
        IpcLimit::Semaphores => format!("{}\t{}\t{}\t{}", sem::MOST_IN_SET, sem::MOST_SEMAPHORES, sem::MOST_OPERATIONS, sem::MOST_SETS),
    };
    format!("{line}\n").into_bytes()
}
