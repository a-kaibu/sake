//! 読み込まれているモジュールのパス。

use sake_winapi::step::Halt;

use super::{Ctx, DllState};

impl<D: DllState> Ctx<'_, '_, D> {
    /// 基底 `base` のモジュールの、Windows の覚えているパス (ANSI)。像の基底でないか、パスを測っていなければ `None`。
    #[must_use]
    pub fn module_path_of(&self, base: u32) -> Option<Vec<u8>> {
        self.view().module_entry(base).map(|(path, _)| path.to_vec())
    }

    /// 読み込まれているモジュールの基底と Windows の覚えているパス (ANSI)。先頭は実行ファイル。
    ///
    /// # Errors
    /// 読み込まれている DLL の集まりかパスを測っていないとき。
    pub fn module_paths(&mut self) -> Result<Vec<(u32, Vec<u8>)>, Halt> {
        let (win, env) = self.whole();
        let bases = win.module_bases(env)?;
        bases
            .into_iter()
            .map(|base| {
                let (path, _) = self.view().module_entry(base).ok_or(Halt::Refused(sake_kernel32_core::cases::Kernel32Case::ModulePathUnmeasured.into()))?;
                Ok((base, path.to_vec()))
            })
            .collect()
    }
}
