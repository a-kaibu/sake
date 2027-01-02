//! `guest/mac/spawn.m` を自前の libSystem で動かし、プロセスを作る呼び出しの出すものを macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod spawning {
    use crate::record;

    /// 記述子の操作と引き継ぎ、子の終わり方、無い名前、`fork` と `execvp`。
    #[test]
    fn processes_spawn_as_on_macos() {
        record::matches_record("spawn", "spawning");
    }
}
