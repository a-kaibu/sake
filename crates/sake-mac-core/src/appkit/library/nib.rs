//! `NSBundle` の nib を読むメソッドの表。

use super::{Assembly, Bundle, Method, Sending, methods};
use crate::objc::Extension;

/// `NSBundle` に足すメソッド。
pub(super) fn extension(assembly: &mut Assembly, bundle: Bundle) -> Extension {
    let load = assembly.looping(Method::Nib(NibMethod::Load), Sending::Nib);
    Extension { class: bundle.0, methods: methods([(b"loadNibNamed:owner:topLevelObjects:", load)]), class_methods: Vec::new() }
}

/// nib のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NibMethod {
    /// `-[NSBundle loadNibNamed:owner:topLevelObjects:]` の始め。
    Load,
    /// `NSApplicationMain` が主の nib を読み始める。
    Main,
}
