//! 絵の画素の持ち方。
//!
//! 画素はゲストのメモリにあり、呼び元の画素をそのまま使う絵と、GDI+ が確保した画素を使う絵がある。写し (GdipCloneImage) は同じ画素を
//! 分け合い、どちらかを書くか貸し出そうとしたときに、その絵の分だけを新しく確保して分かれる (guest/gdipshare.golden)。


use core::fmt::Debug;

use sake::end::{Broken, End};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdiplus_core::image::leave::Discard;
use sake_gdiplus_core::image::rotate::Need;
use sake_winapi::alloc::Allocate;
use sake_save::Save;
use sake::win::ctx::Ctx;
use crate::Gdiplus;
use crate::needs;

mod held;




pub(crate) use sake_gdiplus_core::image::sheets::Sheets;
