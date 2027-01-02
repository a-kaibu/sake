//! gdi32 の計算と状態。
//!
//! この crate は `sake` を引かない。ゲストのメモリ・時計・画面は名指せず、受けた値から答えを作るだけなので、試験はゲストを動かさずに
//! 済む。ゲストの引数を読み、答えを書き戻すのは `sake-gdi32` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod advances;
pub mod ansispan;
pub mod baseunits;
pub mod bitmapbits;
pub mod blend;
pub mod blt;
pub mod brushing;
pub mod callbacks;
pub mod canvas;
pub mod charwidths;
pub mod cases;
pub mod charset;
pub mod clipping;
pub mod colortable;
pub mod colorref;
pub mod colorspace;
pub mod dash;
pub mod dc;
pub mod describing;
pub mod devcaps;
pub mod dibits;
pub mod dibsection;
pub mod display;
pub mod drawing;
pub mod extras;
pub mod extpen;
pub mod faces;
pub mod family;
pub mod figures;
pub mod fnt;
pub mod fontdata;
pub mod fontlanguage;
pub mod fonted;
pub mod fonttables;
pub mod lettering;
pub mod freeing;
pub mod glyphform;
pub mod glyphoutline;
pub mod halftone;
pub mod icm;
pub mod indexed;
pub mod ink;
pub mod inside;
pub mod kerning;
pub mod letter;
pub mod letters;
pub mod lending;
pub mod fontfiles;
pub mod logfont;
pub mod memfonts;
pub mod line;
pub mod look;
pub mod making;
pub mod measured;
pub mod measures;
pub mod metafile;
pub mod mono;
pub mod objects;
pub mod outline;
pub mod outlinemetrics;
pub mod stockraster;
pub mod packed;
pub mod paint;
pub mod palette;
pub mod placing;
pub mod paths;
pub mod parallelogram;
pub mod pixels;
pub mod pixelformat;
pub mod placement;
pub mod printing;
pub mod progress;
pub mod queries;
pub mod regions;
pub mod rows;
pub mod ruler;
pub mod runs;
pub mod scaling;
pub mod sectioned;
pub mod selecting;
pub mod shaping;
pub mod shared;
pub mod smooth;
pub mod sprite;
pub mod state;
pub mod stroke;
pub mod stencil;
pub mod stretch;
pub mod strip;
pub mod surface;
#[cfg(test)]
mod testing;
pub mod textdraw;
pub mod textface;
pub mod textmetrics;
pub mod textout;
pub mod textspan;
pub mod window;
pub mod windowed;
pub mod tile;
pub mod transfer;
pub mod tools;
pub mod typeface;
pub mod typeset;

/// 進み具合の棒の上を流れる光の幅。
pub const LIGHT_SPAN: i32 = 127;
