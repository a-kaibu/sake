//! 全画面の装置の画面と窓の切り替え。user32 の入口を一つずつ呼ぶ順を決める。
//!
//! Windows 実機 (guest/d3d8full.golden) の順: 全画面にするときは画面の大きさを替えてから窓を覆い、戻すときは窓の様式を戻してから
//! 画面の大きさを戻す。全画面から全画面へは、様式を戻して、画面の大きさを替えて、覆い直す。

#[cfg(test)]
mod tests;

use sake_save::Save;

use super::release::Full;

/// user32 の入口の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenCall {
    /// 窓の様式を戻す。
    Uncover {
        /// 窓。
        window: u32,
        /// 戻す様式。
        style: u32,
        /// 戻す拡張の様式。
        ex_style: u32,
    },
    /// 画面の大きさを替える。
    Mode {
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
    },
    /// 窓を画面いっぱいに覆う。結果は前の様式。
    Cover {
        /// 窓。
        window: u32,
    },
}

/// 残りの切り替え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Switch {
    /// 先に様式を戻す窓。
    leave: Option<Full>,
    /// 画面の大きさ。`None` なら替えない。
    screen: Option<[u32; 2]>,
    /// その後で覆う窓。
    cover: Option<Full>,
    /// 覆う呼び出しを出したか。
    covering: bool,
}

impl Switch {
    /// `leave` の様式を戻し、画面を `screen` にして、`cover` を覆う切り替え。
    ///
    /// # 契約
    /// - 後: 渡した順の切り替え @test(tests::the_calls_leave_then_resize_then_cover) @test(sake::guests d3d8full::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(leave: Option<Full>, screen: Option<[u32; 2]>, cover: Option<Full>) -> Switch {
        Switch { leave, screen, cover, covering: false }
    }

    /// 次の呼び出し。
    ///
    /// # 契約
    /// - 後: 様式を戻す、画面の大きさを替える、覆うの順に一つずつ。残りが無ければ `None` @test(tests::the_calls_leave_then_resize_then_cover)
    pub fn call(&mut self) -> Option<ScreenCall> {
        if let Some(full) = self.leave.take() {
            return Some(ScreenCall::Uncover { window: full.window, style: full.style, ex_style: full.ex_style });
        }
        if let Some([width, height]) = self.screen.take() {
            return Some(ScreenCall::Mode { width, height });
        }
        let full = self.cover.filter(|_| !self.covering)?;
        self.covering = true;
        Some(ScreenCall::Cover { window: full.window })
    }

    /// 呼び出しの結果を受ける。
    ///
    /// # 契約
    /// - 後: 覆う呼び出しの結果は、覆った窓の前の様式 @test(tests::the_calls_leave_then_resize_then_cover)
    pub fn returned(&mut self, result: u32) {
        if let Some(full) = self.cover.as_mut().filter(|_| self.covering) {
            full.style = result;
        }
    }

    /// 覆った窓。
    ///
    /// # 契約
    /// - 後: 覆う切り替えなら、その窓と戻すときの値 @test(tests::the_calls_leave_then_resize_then_cover)
    #[must_use]
    pub const fn covered(&self) -> Option<Full> {
        self.cover
    }
}
