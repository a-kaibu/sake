//! 性質の試験の使う、Linux の決まりの表。

use sake_files::store::InMemory;
use sake_files::{Failure, Files, Identity, Process, Rules, Start, Time};

pub const OWNER: Identity = Identity { user: 1000, group: 1000 };
pub const SYSTEM: Identity = Identity { user: 0, group: 0 };

/// 装置と `/proc` のある、空の表。
pub fn files() -> Result<Files<InMemory>, Failure> {
    let start = Start { process: Process(2), identity: OWNER, root: OWNER, mode: 0o700, mask: 0o022, descriptors: 64, now: Time { seconds: 5, nanos: 0 } };
    let mut files = Files::new(Rules::LINUX, start, InMemory::new(1 << 24));
    files.show_devices(SYSTEM)?;
    files.show_processes(SYSTEM)?;
    Ok(files)
}
