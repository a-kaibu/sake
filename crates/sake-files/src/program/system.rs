//! 機械の様子を見せる `/sys`。CPU が一つ、記憶の固まり (ノード) が一つの機械。

use crate::store::Store;
use crate::tree::{Fixed, NewBody, Origin, Told};
use crate::{Answer, Files, Identity};

/// `/sys` そのものの権限。
const TOP_RIGHTS: u16 = 0o555;
/// 中のディレクトリの権限。
const DIRECTORY_RIGHTS: u16 = 0o755;
/// 値の権限。
const VALUE_RIGHTS: u16 = 0o444;

/// `/sys` の下のディレクトリ。並びは付けたのが新しい順なので、名前の順と逆に置く。
const DIRECTORIES: [&[u8]; 20] = [
    b"/sys/power", b"/sys/module", b"/sys/kernel", b"/sys/fs", b"/sys/firmware", b"/sys/devices", b"/sys/dev", b"/sys/dev/char", b"/sys/dev/block", b"/sys/class", b"/sys/bus", b"/sys/block",
    b"/sys/devices/system", b"/sys/devices/system/node", b"/sys/devices/system/cpu", b"/sys/devices/system/node/node0", b"/sys/devices/system/cpu/cpu0",
    b"/sys/devices/system/cpu/cpu0/topology", b"/sys/devices/virtual", b"/sys/fs/cgroup",
];

/// 一つだけの CPU の、`topology` の下の名前と値。
const TOPOLOGY: [(&[u8], Fixed); 16] = [
    (b"cluster_cpus", Fixed::CpuMask), (b"cluster_cpus_list", Fixed::CpuList), (b"cluster_id", Fixed::Index), (b"core_cpus", Fixed::CpuMask),
    (b"core_cpus_list", Fixed::CpuList), (b"core_id", Fixed::Index), (b"core_siblings", Fixed::CpuMask), (b"core_siblings_list", Fixed::CpuList),
    (b"die_cpus", Fixed::CpuMask), (b"die_cpus_list", Fixed::CpuList), (b"die_id", Fixed::Index), (b"package_cpus", Fixed::CpuMask),
    (b"package_cpus_list", Fixed::CpuList), (b"physical_package_id", Fixed::Index), (b"thread_siblings", Fixed::CpuMask),
    (b"thread_siblings_list", Fixed::CpuList),
];

/// `/sys/devices/system` と `/sys/kernel` の下の値。
const VALUES: [(&[u8], Fixed); 14] = [
    (b"/sys/devices/system/cpu/kernel_max", Fixed::Index),
    (b"/sys/devices/system/cpu/possible", Fixed::CpuList),
    (b"/sys/devices/system/cpu/present", Fixed::CpuList),
    (b"/sys/devices/system/cpu/online", Fixed::CpuList),
    (b"/sys/devices/system/cpu/offline", Fixed::Nothing),
    (b"/sys/devices/system/cpu/isolated", Fixed::Nothing),
    (b"/sys/devices/system/node/possible", Fixed::Index),
    (b"/sys/devices/system/node/online", Fixed::Index),
    (b"/sys/devices/system/node/has_cpu", Fixed::Index),
    (b"/sys/devices/system/node/has_normal_memory", Fixed::Index),
    (b"/sys/devices/system/node/node0/cpulist", Fixed::CpuList),
    (b"/sys/devices/system/node/node0/cpumap", Fixed::CpuMask),
    (b"/sys/devices/system/node/node0/distance", Fixed::LocalDistance),
    (b"/sys/kernel/cpu_byteorder", Fixed::ByteOrder),
];

impl<S: Store> Files<S> {
    /// `/sys` を置く。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/sys/devices/system/cpu` に CPU が一つ @test(system_tree_matches_linux)
    /// - 失敗: 変えうる self.tree — 前の名前を置いた後で断る
    pub(super) fn show_system(&mut self, system: Identity) -> Answer<()> {
        self.found_volume(b"/sys", (system, TOP_RIGHTS), Origin::System)?;
        for directory in DIRECTORIES {
            self.expose(directory, NewBody::Directory, (system, DIRECTORY_RIGHTS), system)?;
        }
        for (name, fixed) in TOPOLOGY {
            let path = [&b"/sys/devices/system/cpu/cpu0/topology/"[..], name].concat();
            self.expose(&path, NewBody::Told(Told::Fixed(fixed)), (system, VALUE_RIGHTS), system)?;
        }
        for (path, fixed) in VALUES {
            self.expose(path, NewBody::Told(Told::Fixed(fixed)), (system, VALUE_RIGHTS), system)?;
        }
        Ok(())
    }
}
