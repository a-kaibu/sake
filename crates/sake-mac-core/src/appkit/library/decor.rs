//! 見た目の持ち物 (色の名前、層、画像の欄、タブの見出しの場所) のメソッドと、その表。

use super::{Assembly, Method, Methods, methods};

/// 名前の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Named {
    /// `+redColor`
    Red,
    /// `+greenColor`
    Green,
    /// `+blueColor`
    Blue,
    /// `+yellowColor`
    Yellow,
    /// `+whiteColor`
    White,
    /// `+blackColor`
    Black,
}

/// 見た目の持ち物のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecorMethod {
    /// `+redColor` などの名前の色。
    Color(Named),
    /// `-[NSColor CGColor]`
    CgColor,
    /// `-[NSView setWantsLayer:]`
    SetWantsLayer,
    /// `-[NSView wantsLayer]`
    WantsLayer,
    /// `-[NSView layer]`
    Layer,
    /// `-[CALayer setBackgroundColor:]`
    SetBackground,
    /// `-[CALayer backgroundColor]`
    Background,
    /// `+[NSImage imageNamed:]`
    ImageNamed,
    /// `-[NSImageView image]`
    Image,
    /// `-[NSImageView setImage:]`
    SetImage,
    /// `-[NSImageView imageFrameStyle]`
    FrameStyle,
    /// `-[NSImageView setImageFrameStyle:]`
    SetFrameStyle,
    /// `-[NSTabView tabPosition]`
    TabPosition,
    /// `-[NSTabView setTabPosition:]`
    SetTabPosition,
    /// `-[NSTabView tabViewType]`
    TabType,
}

/// クラスごとの表。
pub(super) struct Tables {
    pub(super) view: Methods,
    pub(super) tabbed: Methods,
    pub(super) color: Methods,
    pub(super) color_class: Methods,
    pub(super) layer: Methods,
    pub(super) image_class: Methods,
    pub(super) picture: Methods,
}

/// `assembly` にメソッドの呼び口を置いて、表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> Tables {
    // `-[NSColor set]`
    let set = assembly.drawing();
    let mut ask = |method: DecorMethod| assembly.ask(Method::Decor(method));
    Tables {
        view: methods([(b"setWantsLayer:", ask(DecorMethod::SetWantsLayer)), (b"wantsLayer", ask(DecorMethod::WantsLayer)), (b"layer", ask(DecorMethod::Layer))]),
        tabbed: methods([(b"tabPosition", ask(DecorMethod::TabPosition)), (b"setTabPosition:", ask(DecorMethod::SetTabPosition)), (b"tabViewType", ask(DecorMethod::TabType))]),
        color: methods([(b"CGColor", ask(DecorMethod::CgColor)), (b"set", set)]),
        color_class: methods([
            (b"redColor", ask(DecorMethod::Color(Named::Red))),
            (b"greenColor", ask(DecorMethod::Color(Named::Green))),
            (b"blueColor", ask(DecorMethod::Color(Named::Blue))),
            (b"yellowColor", ask(DecorMethod::Color(Named::Yellow))),
            (b"whiteColor", ask(DecorMethod::Color(Named::White))),
            (b"blackColor", ask(DecorMethod::Color(Named::Black))),
        ]),
        layer: methods([(b"setBackgroundColor:", ask(DecorMethod::SetBackground)), (b"backgroundColor", ask(DecorMethod::Background))]),
        image_class: methods([(b"imageNamed:", ask(DecorMethod::ImageNamed))]),
        picture: methods([
            (b"image", ask(DecorMethod::Image)),
            (b"setImage:", ask(DecorMethod::SetImage)),
            (b"imageFrameStyle", ask(DecorMethod::FrameStyle)),
            (b"setImageFrameStyle:", ask(DecorMethod::SetFrameStyle)),
        ]),
    }
}
