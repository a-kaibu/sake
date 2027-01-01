//! 会話の相手への入力: ポインタを押し、キーを打つ。打ち終わるまでの出来事を受ける。

use sake_geom::Point;
use sake_x11::keyboard::Stroke;

use super::talk::Talk;

impl Talk<'_> {
    pub(super) fn click(&mut self, x: i16, y: i16) {
        self.target.click(Point { x, y });
        self.sync();
    }

    pub(super) fn type_text(&mut self, text: &str) {
        for letter in text.bytes() {
            self.target.type_stroke(Stroke::typing(letter).unwrap());
        }
        self.sync();
    }

    /// キーの組 (`ctrl+a`) を順に打つ。
    pub(super) fn press(&mut self, chords: &[&str]) {
        for chord in chords {
            self.target.type_stroke(Stroke::pressing(chord.parse().unwrap()).unwrap());
        }
        self.sync();
    }
}
