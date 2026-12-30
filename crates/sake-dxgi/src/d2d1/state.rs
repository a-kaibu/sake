//! 描画先の状態 (変換、滑らかさ、印、一インチの点の数、大きさ) を読み書きする方法。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。


pub(super) mod view;

