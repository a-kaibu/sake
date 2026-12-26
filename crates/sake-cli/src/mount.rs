//! `--mount <ゲストの名前>=<ホストのファイルかディレクトリ>`: ホストのものを、ゲストの木の根からの名前に写して置く
//! (動的リンカと共有ライブラリなど)。ディレクトリは中を全て写し、シンボリックリンクは指す名前のままのリンクにする。

use std::path::{Path, PathBuf};

use sake_files::store::Store;
use sake_linux::disk::{Disk, Hosted};

/// 一つの指定。
#[derive(Debug, PartialEq, Eq)]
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

    /// `disk` に写して置く。
    pub(crate) fn put<S: Store>(&self, disk: &mut Disk<S>) -> Result<(), String> {
        let mut waiting = vec![(self.guest.clone(), self.host.clone())];
        while let Some((guest, host)) = waiting.pop() {
            let read = |error: std::io::Error| format!("{}: {error}", host.display());
            // (指定した名前がリンクなら、指す先を写す。中のリンクはリンクのまま)
            let found = if host == self.host { std::fs::metadata(&host) } else { std::fs::symlink_metadata(&host) }.map_err(read)?;
            let place = |disk: &mut Disk<S>, what: Hosted<'_>| disk.host_put(guest.as_bytes(), what).map_err(|failure| format!("{guest} を置けない: {failure:?}"));
            if found.is_dir() {
                // (根は始めから在る)
                if guest != "/" {
                    place(disk, Hosted::Folder)?;
                }
                for entry in std::fs::read_dir(&host).map_err(read)? {
                    let entry = entry.map_err(read)?;
                    let name = entry.file_name().into_string().map_err(|_| format!("{}: 名前が UTF-8 でない", entry.path().display()))?;
                    waiting.push((format!("{}/{name}", guest.trim_end_matches('/')), entry.path()));
                }
            } else if found.is_symlink() {
                let to = std::fs::read_link(&host).map_err(read)?;
                place(disk, Hosted::Link(text(&to)?.as_bytes()))?;
            } else if found.is_file() {
                let contents = std::fs::read(&host).map_err(read)?;
                place(disk, Hosted::Program(&contents))?;
            } else {
                return Err(format!("{}: ファイルでもディレクトリでもリンクでもない", host.display()));
            }
        }
        Ok(())
    }
}

/// `path` の UTF-8 の名前。
fn text(path: &Path) -> Result<&str, String> {
    path.to_str().ok_or_else(|| format!("{}: 名前が UTF-8 でない", path.display()))
}
