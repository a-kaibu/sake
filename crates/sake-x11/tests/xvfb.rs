//! 本物の X サーバー (X.Org の Xvfb) との比較。同じ要求の列を Xvfb と [`sake_x11::Server`] に送り、返事・誤り・出来事の
//! 並びが同じことを確かめる。違ってよいのはサーバーが選ぶ番号 (根のウィンドウ、接続の番号の土台) と時刻だけ。
//!
//! Xvfb が要る (Debian・Ubuntu の xvfb)。

#![cfg(target_os = "linux")]

#[cfg(test)]
#[path = "xvfb/compared.rs"]
mod compared;
