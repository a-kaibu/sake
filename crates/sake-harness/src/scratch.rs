//! 試験の一時ディレクトリ。
//!
//! 試験は並べて走る (同じプロセスの中の複数のスレッドと、nextest の複数のプロセス)。決まった名前の
//! ディレクトリを使うと、同時に走る試験が互いのファイルを消し合う。[`Scratch::new`] は
//! `create_dir` (在れば失敗する) で名前を取るので、同時に作っても二つが同じディレクトリを
//! 得ることは無い。大域の数え (static) は使わない: 名前が埋まっていたら次の番号を試す。
//! 落ちた試験 (panic) の後でも [`Drop`] が消す。
//! 試験の一時ディレクトリは必ずここで作る。

use std::io;
use std::path::{Path, PathBuf};

/// 名前を取るのを諦めるまでの試しの数 (前の走りが残した同じ名前が、これだけ続くことは無い)。
const ATTEMPTS: u32 = 1 << 16;

/// 試験だけが使う、消えるディレクトリ。
#[derive(Debug)]
pub struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    /// ホストの一時ディレクトリの下に、まだ無い `sake-<label>-<pid>-<n>` を作る。
    ///
    /// # Errors
    /// ディレクトリを作れない (一時ディレクトリが無い・書けない・名前が全て埋まっている) とき。
    pub fn new(label: &str) -> io::Result<Scratch> {
        Scratch::under(&std::env::temp_dir(), label)
    }

    /// `parent` の下に、まだ無い `sake-<label>-<pid>-<n>` を作る。
    ///
    /// # Errors
    /// ディレクトリを作れない (`parent` が無い・書けない・名前が全て埋まっている) とき。
    pub fn under(parent: &Path, label: &str) -> io::Result<Scratch> {
        let pid = std::process::id();
        let mut last = io::ErrorKind::AlreadyExists;
        for n in 0..ATTEMPTS {
            let dir = parent.join(format!("sake-{label}-{pid}-{n}"));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok(Scratch { dir }),
                // Windows は、消し終わっていないディレクトリの名前に PermissionDenied を返す。親に書けないときも同じなので、最後の失敗を返す。
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists || cfg!(windows) && error.kind() == io::ErrorKind::PermissionDenied => last = error.kind(),
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(last, format!("{}: sake-{label}-{pid}-* のどれも作れない", parent.display())))
    }

    /// ディレクトリの道筋。
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// ディレクトリの中の `name` の道筋。
    #[must_use]
    pub fn join(&self, name: impl AsRef<Path>) -> PathBuf {
        self.dir.join(name)
    }

    /// ディレクトリの中に、名前と中身の組 `files` のファイルを書く。
    ///
    /// # Errors
    /// 書けないファイルがあれば、その誤り (先のファイルは書いたまま)。
    pub fn write(&self, files: &[(&str, &[u8])]) -> io::Result<()> {
        for (name, bytes) in files {
            std::fs::write(self.dir.join(name), bytes)?;
        }
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // 消せなくても (試験がファイルを開いたまま、など) 試験の結果は変えない。一時ディレクトリに残るだけ。
        drop(std::fs::remove_dir_all(&self.dir));
    }
}
