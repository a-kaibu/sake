//! プロセスを作るホストの呼び出し。

/// `posix_spawn` の一族と `waitpid` の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spawning {
    /// `posix_spawn_file_actions_init`
    ActionsInit,
    /// `posix_spawn_file_actions_destroy`
    ActionsDestroy,
    /// `posix_spawn_file_actions_adddup2`
    ActionsDuplicate,
    /// `posix_spawnattr_init`
    AttributesInit,
    /// `posix_spawnattr_destroy`
    AttributesDestroy,
    /// `posix_spawnattr_setflags`
    SetFlags,
    /// `posix_spawnattr_setpgroup`
    SetGroup,
    /// `posix_spawnattr_setsigdefault`
    SetDefaults,
    /// `posix_spawn`
    Spawn,
    /// `posix_spawnp`
    SpawnPath,
    /// `waitpid`
    Wait,
    /// `fork`
    Fork,
    /// `execvp`
    Execute,
}
