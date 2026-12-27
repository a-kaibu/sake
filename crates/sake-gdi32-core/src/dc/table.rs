//! 処理の関数が借りる DC の表。

use sake_raster::gdi::map::Mapping;
use sake_winapi::args::Hdc;

use super::Attributes;
use crate::placement::Placement;

/// DC の表。DC でないハンドルには `None`。
pub trait Dcs {
    /// DC の属性。
    fn attributes(&self, dc: Hdc) -> Option<&Attributes>;

    /// 書き換える DC の属性。
    fn attributes_mut(&mut self, dc: Hdc) -> Option<&mut Attributes>;

    /// DC の写像とペンの位置。
    fn placement(&self, dc: Hdc) -> Option<&Placement>;

    /// DC の写像を `change` で変える。写し方が変われば、記録の途中のパスの次の線は新しい輪郭を始める。
    fn remap(&mut self, dc: Hdc, change: &mut dyn FnMut(&mut Mapping)) -> Option<()>;
}
