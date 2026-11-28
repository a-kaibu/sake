//! プロセスの名前とコマンド行 (kernel32 の `GetCommandLineA`・`GetModuleFileNameA`)。
//!
//! 実行ファイルは記憶域の根に置いたことにする: パスは `C:\<名前>`、コマンド行は `"C:\<名前>"` に
//! 空白一つと引数を続けたもの ([`crate::run::Program::command_line`])。コマンド行はプロセスを作るときに
//! システムの範囲へ一度だけ置き、`GetCommandLineA` はいつも同じ指し先を返す (guest/process.golden)。

use super::api::{Api, At, api, write_guest};
use super::error::WinError;
use super::{Env, PAGE, Reply, Windows, state};
use crate::end::End;
use crate::guest::align_up;
use kome::Resource;

/// プロセスの名前とコマンド行の関数。
pub static APIS: [Api; 2] = [
    api!("kernel32", "GetCommandLineA", get_command_line_a, 0),
    api!("kernel32", "GetModuleFileNameA", get_module_file_name_a, 3),
];

/// プロセスの名前とコマンド行。
#[derive(Debug, Default)]
pub(super) struct Process {
    /// 実行ファイルのパス。
    exe_path: String,
    /// ゲストのメモリに置いたコマンド行 (0 で終わる)。
    command_line: u32,
}

impl Windows {
    /// 実行ファイルのパスとコマンド行を置く。
    pub(super) fn place_process_text(&mut self, env: &mut Env<'_>, program: crate::run::Program<'_>) -> Result<Result<(), Resource>, End> {
        let mut text = program.command_line().into_bytes();
        text.push(0);
        let len = u32::try_from(text.len()).ok().and_then(|len| align_up(len, PAGE)).ok_or(state("コマンド行の長さ"))?;
        let block = match self.system_block(env, len)? {
            Ok(block) => block,
            Err(resource) => return Ok(Err(resource)),
        };
        env.mem(self.process, |mem| mem.write(block, &text))?.map_err(|_| state("コマンド行を書けない"))?;
        self.process_text = Process { exe_path: format!("C:\\{}", program.name.get()), command_line: block.get() };
        Ok(Ok(()))
    }

    /// 基底が `module` のモジュール (0 は実行ファイル) のパス。
    fn module_path(&self, module: u32) -> Option<&str> {
        if module == 0 || module == self.image_base {
            return Some(&self.process_text.exe_path);
        }
        self.modules.iter().find(|loaded| loaded.base == module).map(|loaded| loaded.path.as_str())
    }
}

fn get_command_line_a(win: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(win.process_text.command_line))
}

/// Windows (Vista 以降) と同じく、収まれば 0 で終えて長さを返し、最後のエラーを 0 にする。収まらなければ `size - 1` 文字と 0 を
/// 書き、`size` と ERROR_INSUFFICIENT_BUFFER を返す。
fn get_module_file_name_a(win: &mut Windows, env: &mut Env<'_>, at: At, [module, buffer, size]: [u32; 3]) -> Result<Reply, End> {
    let Some(path) = win.module_path(module) else {
        return win.fail(env, at.thread, WinError::MOD_NOT_FOUND, 0);
    };
    let mut text = path.as_bytes().to_vec();
    let length = u32::try_from(text.len()).map_err(|_| state("パスの長さ"))?;
    let fits = length < size;
    if !fits {
        text.truncate(usize::try_from(size.saturating_sub(1)).map_err(|_| state("バッファの大きさ"))?);
    }
    if size != 0 {
        text.push(0);
        if let Err(reply) = write_guest(win, env, at, buffer, &text)? {
            return Ok(reply);
        }
    }
    if fits {
        // 成功は最後のエラーを 0 にする (guest/process.golden の module.error)。
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
        return Ok(Reply::Return(length));
    }
    win.fail(env, at.thread, WinError::INSUFFICIENT_BUFFER, size)
}
