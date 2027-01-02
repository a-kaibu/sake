//! `--mount <ゲストの名前>=<ホストのファイルかディレクトリ>`: ホストのものを、ゲストの木の根からの名前に写して置く
//! (動的リンカと共有ライブラリなど)。ディレクトリは中を全て写し、シンボリックリンクは指す名前のままのリンクにする。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sake_files::{Hosted, Stamp, Time};

/// 一つの指定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mount {
    /// ゲストの根からの名前。
    guest: String,
    /// ホストの名前。
    host: PathBuf,
}

impl Mount {
    /// 指定 `text`。
    pub(crate) fn parse(text: &str) -> Result<Mount, String> {
        let (guest, host) = text.split_once('=').filter(|(guest, host)| guest.starts_with('/') && !host.is_empty()).ok_or_else(|| format!("--mount の値 {text}: </ で始まるゲストの名前>=<ホストの名前>"))?;
        Ok(Mount { guest: guest.to_owned(), host: PathBuf::from(host) })
    }

    /// ホストの `host` を、ゲストの根からの名前 `guest` に写す指定。
    pub(crate) const fn at(guest: String, host: PathBuf) -> Mount {
        Mount { guest, host }
    }

    /// `mounts` の物を、上のディレクトリから順に `place` に渡す。時刻はホストのもの。ディレクトリの時刻は、
    /// 中に物を置くと変わるので、全部を置いた後にもう一度渡す。
    pub(crate) fn put_all<E: core::fmt::Debug>(mounts: &[Mount], mut place: impl FnMut(&[u8], Hosted<'_>) -> Result<(), E>) -> Result<(), String> {
        let mut folders = Vec::new();
        for mount in mounts {
            mount.put(&mut folders, &mut place)?;
        }
        for (guest, stamp) in folders {
            place(guest.as_bytes(), Hosted::Folder(stamp)).map_err(|failure| format!("{guest} の時刻を置けない: {failure:?}"))?;
        }
        Ok(())
    }

    /// この指定の物を `place` に渡し、置いたディレクトリと時刻を `folders` に足す。
    fn put<E: core::fmt::Debug>(&self, folders: &mut Vec<(String, Stamp)>, place: &mut impl FnMut(&[u8], Hosted<'_>) -> Result<(), E>) -> Result<(), String> {
        let mut waiting = vec![(self.guest.clone(), self.host.clone())];
        while let Some((guest, host)) = waiting.pop() {
            let read = |error: std::io::Error| format!("{}: {error}", host.display());
            // (指定した名前がリンクなら、指す先を写す。中のリンクはリンクのまま)
            let found = if host == self.host { std::fs::metadata(&host) } else { std::fs::symlink_metadata(&host) }.map_err(read)?;
            let stamp = Stamp::At(time(found.modified().map_err(read)?));
            let mut place = |what: Hosted<'_>| place(guest.as_bytes(), what).map_err(|failure| format!("{guest} を置けない: {failure:?}"));
            if found.is_dir() {
                // (根は始めから在る)
                if guest != "/" {
                    place(Hosted::Folder(stamp))?;
                    folders.push((guest.clone(), stamp));
                }
                for entry in std::fs::read_dir(&host).map_err(read)? {
                    let entry = entry.map_err(read)?;
                    let name = entry.file_name().into_string().map_err(|_| format!("{}: 名前が UTF-8 でない", entry.path().display()))?;
                    waiting.push((format!("{}/{name}", guest.trim_end_matches('/')), entry.path()));
                }
            } else if found.is_symlink() {
                let to = std::fs::read_link(&host).map_err(read)?;
                place(Hosted::Link(text(&to)?.as_bytes(), stamp))?;
            } else if found.is_file() {
                let contents = std::fs::read(&host).map_err(read)?;
                place(Hosted::Program(&contents, stamp))?;
            } else {
                return Err(format!("{}: ファイルでもディレクトリでもリンクでもない", host.display()));
            }
        }
        Ok(())
    }
}

/// ホストの時刻 `host`。
fn time(host: SystemTime) -> Time {
    match host.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => Time::after_epoch(after),
        Err(before) => Time::before_epoch(before.duration()),
    }
}

/// `path` の UTF-8 の名前。
fn text(path: &Path) -> Result<&str, String> {
    path.to_str().ok_or_else(|| format!("{}: 名前が UTF-8 でない", path.display()))
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;

    /// 渡された時刻。
    fn stamp(what: Hosted<'_>) -> Stamp {
        match what {
            Hosted::Folder(stamp) | Hosted::Program(_, stamp) | Hosted::Link(_, stamp) => stamp,
        }
    }

    /// 写す物の時刻はホストのもので、ディレクトリは中を置いた後にもう一度渡る。
    #[test]
    fn a_mount_carries_the_host_times() {
        let folder = std::env::temp_dir().join(format!("sake-mount-times-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let modified = SystemTime::UNIX_EPOCH.checked_add(Duration::new(1_000_000, 5)).unwrap();
        std::fs::write(folder.join("file"), b"x").unwrap();
        std::fs::File::options().write(true).open(folder.join("file")).unwrap().set_modified(modified).unwrap();
        std::fs::File::open(&folder).unwrap().set_modified(modified).unwrap();
        let mut placed = Vec::new();
        Mount::put_all(&[Mount::at("/d".to_owned(), folder.clone())], |path, what| {
            placed.push((path.to_vec(), stamp(what)));
            Ok::<(), ()>(())
        })
        .unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        let wanted = Stamp::At(Time { seconds: 1_000_000, nanos: 5 });
        let wanted = [&b"/d"[..], b"/d/file", b"/d"].map(|path| (path.to_vec(), wanted));
        assert_eq!(placed, wanted);
    }
}
