//! user32 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、メッセージを送り、答えを書き戻すのは `sake-user32` である。ウィンドウのハンドルは型引数で受ける。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

#[cfg(test)]
mod testing;
pub mod accesskeys;
pub mod ask;
pub mod atoms;
pub mod bar;
pub mod captionicons;
pub mod windowmenu;
pub mod windowwords;
pub mod caret;
pub mod cases;
pub mod batch;
pub mod cascade;
pub mod changes;
pub mod charstep;
pub mod child;
pub mod classscope;
pub mod clipboard;
pub mod color;
#[cfg(test)]
mod corners;
pub mod dialog;
pub mod dde;
pub mod dpi;
pub mod drawtext;
pub mod edge;
pub mod edit_frame;
pub mod field;
pub mod memo;
pub mod menutemplate;
pub mod mapping;
pub mod marks;
pub mod window;
pub mod windows;
pub mod border;
pub mod paints;
pub mod update;
pub mod menubar;
pub mod message;
pub mod minmax;
pub mod flash;
pub mod focus;
pub mod frames;
pub mod metrics;
pub mod msgbox;
pub mod notify;
pub mod offscreen;
pub mod paging;
pub mod order;
pub mod owner;
pub mod placing;
pub mod pointer;
pub mod popup;
pub mod posted;
pub mod printf;
pub mod props;
pub mod rawwords;
pub mod rawdata;
pub mod progress;
pub mod queue;
pub mod fronting;
pub mod rects;
pub mod screenchange;
pub mod screenmode;
pub mod richdoc;
pub mod richedit;
pub mod restack;
pub mod send;
pub mod showing;
pub mod screen;
pub mod scroll;
pub mod scrollctl;
pub mod restyle;
pub mod shift;
pub mod hit;
pub mod hung;
pub mod insets;
pub mod input;
pub mod keys;
pub mod layout;
pub mod hotkey;
pub mod icon;
pub mod iconres;
pub mod le;
pub mod listview;
pub mod look;
pub mod longs;
pub mod selection;
pub mod template;
pub mod timers;
pub mod typing;
pub mod unparent;
pub mod wow;
pub mod stretched;
pub mod styles;
pub mod switches;
pub mod tab;
pub mod tabbing;
pub mod track;
pub mod zoomed;
