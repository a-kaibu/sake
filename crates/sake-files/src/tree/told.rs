//! 内容を OS の層が作るファイルの種類。

use crate::Process;

/// `/proc/sysvipc` の下の一覧の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ipc {
    /// `msg`。
    Messages,
    /// `sem`。
    Semaphores,
    /// `shm`。
    Segments,
}

/// 乱数の識別子の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identifier {
    /// 起動してから変わらないもの (`boot_id`)。
    Boot,
    /// 先頭から読むたびに新しいもの (`uuid`)。
    Fresh,
}

/// `/proc` の、OS の層が内容を作るファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// プロセスのメモリの対応の並び (`/proc/<番号>/maps`)。
    Maps(Process),
    /// 対応ごとの量と旗 (`/proc/<番号>/smaps`)。
    Smaps(Process),
    /// コアに書く範囲の選び方 (`/proc/<番号>/coredump_filter`)。読むと今の値、書くと値が決まる。
    CoreFilter(Process),
    /// `/proc/locks`。
    Locks,
    /// `/proc/sys/kernel/random` の `boot_id` と `uuid`。
    Identifier(Identifier),
    /// `/proc/<番号>/fdinfo/<記述子>`。
    Descriptor(Process, i32),
    /// 始めのスタックに置いた補助ベクトル (`/proc/<番号>/auxv`)。
    AuxiliaryVector(Process),
    /// プロセスのアドレス空間 (`/proc/<番号>/mem`)。読み書きの位置は番地で、内容は持たず、OS の層が空間を読み書きする。
    AddressSpace(Process),
    /// `/proc/sysvipc` の下の一覧。
    Listed(Ipc),
    /// `/proc/vmstat`。
    Paging,
    /// `/proc/<番号>/statm`。
    Sizes(Process),
    /// `/proc/<番号>/limits`。
    Limits(Process),
    /// プロセスの引数の並び (`/proc/<番号>/cmdline`)。読むたびに今のメモリから作る。
    Arguments(Process),
    /// プロセスの名前 (`/proc/<番号>/comm`)。先頭から読むときに作る。そのプロセス自身が書くと名前が替わる。
    Name(Process),
    /// プロセスの環境の並び (`/proc/<番号>/environ`)。引数の並びと同じく、読むたびに今のメモリから作る。
    Environment(Process),
    /// プロセスの様子の一行 (`/proc/<番号>/stat`)。先頭から読むときに作り、続きはその写しを読む。
    Status(Process),
    /// プロセスの様子の欄の並び (`/proc/<番号>/status`)。`stat` と同じく、先頭から読むときに作る。
    Report(Process),
    /// プロセスに繋がっている所の並び (`/proc/<番号>/mounts` と `mountinfo`)。`stat` と同じく、先頭から読むときに作る。
    Mounts(Process, MountList),
    /// CPU の様子 (`/proc/cpuinfo`)。同じく先頭から読むときに作る。
    Processors,
    /// 主記憶の様子 (`/proc/meminfo`)。同じく先頭から読むときに作る。
    Memory,
    /// 起動からの時間 (`/proc/uptime`)。同じく先頭から読むときに作る。
    Uptime,
    /// 負荷の平均 (`/proc/loadavg`)。同じく先頭から読むときに作る。
    Load,
    /// CPU の時間と数え上げ (`/proc/stat`)。同じく先頭から読むときに作る。
    Statistics,
    /// AF_UNIX のソケットの並び (`/proc/<番号>/net/unix`)。先頭から読むときに作る。
    LocalSockets,
    /// 利用者の名前空間の番号の対応 (`/proc/<番号>/uid_map` など)。先頭から読むときに作り、書くと対応が決まる。
    IdMap(Process, IdFile),
    /// `/proc/<番号>/personality`。
    Personality(Process),
    /// `/proc/<番号>/timens_offsets`。
    TimeOffsets(Process),
    /// 動いている間は変わらないもの。
    Fixed(Fixed),
}

/// 番号の対応のファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdFile {
    /// `uid_map`。
    Users,
    /// `gid_map`。
    Groups,
    /// `setgroups`。
    Setgroups,
}

/// 繋がっている所の並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountList {
    /// `/proc/<番号>/mounts` (`/etc/fstab` と同じ欄)。
    Table,
    /// `/proc/<番号>/mountinfo` (番号・親・装置の番号を持つ)。
    Info,
}

/// System V IPC の上限の設定 (`/proc/sys/kernel` の下)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IpcLimit {
    /// メッセージのキューの数の上限 (`msgmni`)。
    MessageQueues,
    /// メッセージ一つの大きさの上限 (`msgmax`)。
    MessageBytes,
    /// キュー一つの大きさの上限の始めの値 (`msgmnb`)。
    QueueBytes,
    /// 共有記憶の固まりの数の上限 (`shmmni`)。
    Segments,
    /// 共有記憶の固まり一つの大きさの上限 (`shmmax`)。
    SegmentBytes,
    /// 共有記憶の全体のページの数の上限 (`shmall`)。
    SegmentPages,
    /// セマフォの上限の四つ組 (`sem`)。
    Semaphores,
}

/// `/proc` の、内容の変わらないファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed {
    /// 一つのプロセスの開ける記述子の数の上限 (`/proc/sys/fs/nr_open`)。
    MostDescriptors,
    /// 待ち受けの列の長さの上限 (`/proc/sys/net/core/somaxconn`)。
    MostWaiting,
    /// 交換領域へ追い出す傾き (`/proc/sys/vm/swappiness`)。
    Swappiness,
    /// 乱数の溜めにある量 (`random/entropy_avail`)。
    Entropy,
    /// 乱数の溜めの大きさ (`random/poolsize`)。
    PoolSize,
    /// 乱数の種を入れ直すまでの秒 (`random/urandom_min_reseed_secs`)。
    ReseedSeconds,
    /// 書き手を起こす乱数の量 (`random/write_wakeup_threshold`)。
    WakeupThreshold,
    /// TCP のソケットの並び (`/proc/<番号>/net/tcp`)。
    Tcp,
    /// UDP のソケットの並び (`/proc/<番号>/net/udp`)。
    Udp,
    /// 生の IP のソケットの並び (`/proc/<番号>/net/raw`)。
    Raw,
    /// 読み込んだモジュールの並び (`/proc/modules`)。
    Modules,
    /// カーネルの版 (`/proc/version`)。
    Version,
    /// 使えるファイルシステムの並び (`/proc/filesystems`)。
    Filesystems,
    /// カーネルの汚れの印 (`/proc/sys/kernel/tainted`)。
    Tainted,
    /// カーネルの記録を特権の利用者だけが読む設定 (`/proc/sys/kernel/dmesg_restrict`)。
    LogRestriction,
    /// 交換領域の並び (`/proc/swaps`)。
    Swaps,
    /// System V IPC の上限の設定。
    Limit(IpcLimit),
    /// CPU の番号の並び (`/sys` の `online` など)。
    CpuList,
    /// CPU の集まりの bit 列 (`/sys` の `cpumap` など)。
    CpuMask,
    /// 一つだけのものの番号 (`/sys` の `core_id` など)。
    Index,
    /// 空の並び (`/sys` の `offline` など)。
    Nothing,
    /// 記憶の固まりから自分への距離。
    LocalDistance,
    /// CPU のバイトの順 (`/sys/kernel/cpu_byteorder`)。
    ByteOrder,
    /// 機械の名前 (`/proc/sys/kernel/hostname`)。
    NodeName,
    /// 領域の名前 (`/proc/sys/kernel/domainname`)。
    DomainName,
    /// OS の名前 (`/proc/sys/kernel/ostype`)。
    SystemName,
    /// カーネルの版の番号 (`/proc/sys/kernel/osrelease`)。
    Release,
    /// 一つのプロセスの持てる補助のグループの数 (`/proc/sys/kernel/ngroups_max`)。
    GroupLimit,
    /// `/proc/<番号>/cgroup`。制御グループの根に居る。
    ControlGroups,
    /// カーネルの知っている権限の一番大きい番号 (`/proc/sys/kernel/cap_last_cap`)。
    LastCapability,
    /// `/proc/sys/kernel/pid_max`。
    MostProcesses,
    /// inotify の列に積める知らせの数 (`/proc/sys/fs/inotify/max_queued_events`)。
    MostEvents,
    /// inotify の記述子の数の上限 (`max_user_instances`)。
    MostInstances,
    /// inotify の見張りの数の上限 (`max_user_watches`)。
    MostWatches,
    /// 記憶の約束しすぎの方針 (`/proc/sys/vm/overcommit_memory`)。
    Overcommit,
    /// カーネルを組み立てた版 (`/proc/sys/kernel/version`)。
    Build,
    /// ブロック装置の区画の並び (`/proc/partitions`)。
    Partitions,
    /// 口ごとの通信の数え上げ (`/proc/<番号>/net/dev`)。
    Devices,
    /// IPv4 の経路の並び (`/proc/<番号>/net/route`)。
    Routes,
    /// ログインした利用者の番号 (`/proc/<番号>/loginuid`)。ログインを通していないので、決まっていない番号。
    LoginUid,
    /// 端末の装置の並び (`/proc/tty/drivers`)。
    TtyDrivers,
}
