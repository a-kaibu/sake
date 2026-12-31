//! Exif の塊の中の IFD を指す所。

use super::*;

impl Meta {
    /// 番目 `at` の Exif の塊の中の IFD。
    pub(super) fn directory(&self, at: usize, nest: Nest) -> Option<&Rc<Block>> {
        let Entry::Block(app) = self.entries.get(at)? else { return None };
        match nest {
            Nest::Image => app.inner(0),
            Nest::Exif => app.inner(0)?.inner(exif::EXIF),
            Nest::Gps => app.inner(0)?.inner(exif::GPS),
            Nest::Thumb => app.inner(exif::THUMB),
            Nest::Interop => app.inner(0)?.inner(exif::EXIF)?.inner(exif::INTEROP),
        }
    }
}

impl Block {
    /// 値の塊であるこの塊の、番目 `at` の中での所。
    pub(super) fn place(&self, at: usize) -> Place {
        let nests = [(Kind::Ifd, Nest::Image), (Kind::Exif, Nest::Exif), (Kind::Gps, Nest::Gps), (Kind::Thumb, Nest::Thumb), (Kind::Interop, Nest::Interop)];
        match nests.iter().find(|(kind, _)| *kind == self.kind) {
            Some((_, nest)) => Place::Directory(at, *nest),
            None => Place::Xmp(at),
        }
    }

    /// 番号 `key` の値の塊。
    fn inner(&self, key: u16) -> Option<&Rc<Block>> {
        self.items.iter().find_map(|item| match (&item.name, &item.value) {
            (Name::Number(number), Value::Block(inner)) if *number == key => Some(inner),
            _ => None,
        })
    }

    /// 塊の名前 `named` が指す、この塊の中の IFD。
    pub(super) fn directory_named(&self, named: Option<Kind>, place: Place) -> Option<Found> {
        let (key, at, nest) = match (self.kind, named?, place) {
            (Kind::App1, Kind::Ifd, Place::Entry(at)) => (0, at, Nest::Image),
            (Kind::Ifd, Kind::Exif, Place::Directory(at, Nest::Image)) => (exif::EXIF, at, Nest::Exif),
            (Kind::Ifd, Kind::Gps, Place::Directory(at, Nest::Image)) => (exif::GPS, at, Nest::Gps),
            (Kind::Exif, Kind::Interop, Place::Directory(at, Nest::Exif)) => (exif::INTEROP, at, Nest::Interop),
            (Kind::App1, Kind::Thumb, Place::Entry(at)) => (exif::THUMB, at, Nest::Thumb),
            _ => return None,
        };
        self.inner(key).map(|_| Found::Block(Place::Directory(at, nest)))
    }
}
