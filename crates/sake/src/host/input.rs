//! 入力の機器の出来事。ホストは届いた順に渡し、互換層が Windows と同じ規則でメッセージと
//! キーの状態にする。ホストの座標とキーはここで Windows の形 (画面の座標、仮想キー、走査コード)
//! に揃える。出来事は記録と再生の対象である (同じ出来事の列からは同じ実行になる)。

use sake_geom::Point;
use sake_save::Save;
use std::collections::VecDeque;

use kome::Instant;

/// 仮想キーの番号 (VK_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Vk(pub u8);

/// 走査コード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Scan {
    /// 下の 8 ビット。
    #[save(1)]
    pub code: u8,
    /// 拡張キー (0xE0 の前置き) か。
    #[save(2)]
    pub extended: bool,
}

/// マウスのボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Button {
    /// 左。
    #[save(1)]
    Left,
    /// 右。
    #[save(2)]
    Right,
    /// 中。
    #[save(3)]
    Middle,
}

/// IME の出来事。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Ime {
    /// 変換を始めた。
    #[save(1)]
    Start,
    /// 変換中の文字列が変わった。
    #[save(2)]
    Compose {
        /// 変換中の文字列。
        #[save(1)]
        text: String,
    },
    /// 文字列を確定した。
    #[save(3)]
    Commit {
        /// 確定した文字列。
        #[save(1)]
        text: String,
    },
    /// 変換を終えた。
    #[save(4)]
    End,
}

/// 入力の機器の出来事一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum InputEvent {
    /// ポインタが画面の座標 (`x`, `y`) へ動いた。
    #[save(1)]
    Move {
        /// 横。
        #[save(1)]
        x: i32,
        /// 縦。
        #[save(2)]
        y: i32,
    },
    /// ボタンを押した・離した。位置はその時のポインタの位置。
    #[save(2)]
    Button {
        /// ボタン。
        #[save(1)]
        button: Button,
        /// 押したか。
        #[save(2)]
        down: bool,
    },
    /// ホイールを回した (120 が一段、正が奥)。
    #[save(3)]
    Wheel {
        /// 量。
        #[save(1)]
        delta: i16,
    },
    /// キーを押した・離した。
    #[save(4)]
    Key {
        /// 仮想キー。
        #[save(1)]
        vk: Vk,
        /// 走査コード。
        #[save(2)]
        scan: Scan,
        /// 押したか。
        #[save(3)]
        down: bool,
    },
    /// 文字を一つ送った (仮想キー VK_PACKET、UTF-16 の単位)。
    #[save(5)]
    Text {
        /// UTF-16 の単位。
        #[save(1)]
        unit: u16,
        /// 押したか。
        #[save(2)]
        down: bool,
    },
    /// ホストのウィンドウがフォーカスを得た・失った (他のアプリへ移った)。
    #[save(6)]
    Focus {
        /// 得たか。
        #[save(1)]
        focused: bool,
    },
    /// IME。
    #[save(7)]
    Ime(#[save(1)] Ime),
    /// 利用者が、ホストの側で最小化したウィンドウを元に戻すよう求めた (Windows のタスクバーのボタン)。
    #[save(8)]
    Restore,
}

/// 届く時刻の順に並べた、まだ届けていない入力。偽のホストと台本の両方が [`Input`] をこれで答える。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending(VecDeque<(Instant, InputEvent)>);

impl Pending {
    /// 時刻 `at` に届く入力を足す (同じ時刻のものは足した順)。
    ///
    /// # 契約
    /// - 後: 時刻 `at` の入力を、同じ時刻のものの後ろ (足した順) に足す @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: self
    pub fn add(&mut self, at: Instant, event: InputEvent) {
        let index = self.0.partition_point(|(due, _)| *due <= at);
        self.0.insert(index, (at, event));
    }

    /// 画面の座標 `at` を左のボタンで、時刻 `press` に押して時刻 `release` に離す入力を足す。
    ///
    /// # 契約
    /// - 後: 時刻 `press` の移動と押し、時刻 `release` の離しを足す @test(sake-host-native::bench bench::a_wait_line_clicks_after_its_delay_at_the_client_point)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 座標はどの値でも (入力へ写すだけ)
    #[flux_rs::spec(fn(&mut Self, Point<i32>, Instant, Instant))]
    pub fn click(&mut self, Point { x, y }: Point<i32>, press: Instant, release: Instant) {
        self.add(press, InputEvent::Move { x, y });
        self.add(press, InputEvent::Button { button: Button::Left, down: true });
        self.add(release, InputEvent::Button { button: Button::Left, down: false });
    }

    /// 時刻 `now` までに届いた一番早い入力を取り出す。
    ///
    /// # 契約
    /// - 拒む: 時刻 `now` までに届いた入力が無ければ `None` で何も変えない
    /// - 後: 時刻 `now` までに届いた一番早い入力を取り出す @test(sake::input input::recorded_input_replays_the_same)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(a_host_without_input_gives_the_golden_run)
    pub fn take(&mut self, now: Instant) -> Option<InputEvent> {
        // 先頭を読むだけで決めてから取り出す (`pop_front_if` の述語は要素を書き換えられる)。
        let (due, _) = self.0.front()?;
        if *due > now {
            return None;
        }
        self.0.pop_front().map(|(_, event)| event)
    }

    /// 次の入力が届く時刻。
    ///
    /// # 契約
    /// - 拒む: 入力が無ければ `None`
    /// - 後: 次の入力が届く時刻 @test(sake::input input::recorded_input_replays_the_same)
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        self.0.front().map(|(due, _)| *due)
    }

    /// まだ届けていない入力の数。
    ///
    /// # 契約
    /// - 後: まだ届けていない入力の数 @test(sake::input input::recorded_input_replays_the_same)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// まだ届けていない入力が無いか。
    ///
    /// # 契約
    /// - 後: まだ届けていない入力が無いか @test(sake::input input::recorded_input_replays_the_same)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 届く順の入力。
    ///
    /// # 契約
    /// - 後: 届く順 (時刻の順、同じ時刻は足した順) の入力 @test(sake::input input::recorded_input_replays_the_same)
    pub fn iter(&self) -> impl Iterator<Item = &(Instant, InputEvent)> {
        self.0.iter()
    }
}

/// 入力の機器。
pub trait Input {
    /// 時刻 `now` までに届いた出来事を、届いた順に一つ。
    ///
    /// # 契約
    /// - 拒む: 時刻 `now` までに届いた出来事が無ければ `None`
    /// - 後: 時刻 `now` までに届いた出来事を、届いた順に一つ取り出す @test(the_input_scenario_matches_windows)
    /// - 変える: self
    fn input(&mut self, now: Instant) -> Option<InputEvent>;
    /// 次の出来事が届く時刻が分かっていれば、その時刻。
    ///
    /// # 契約
    /// - 拒む: 次の出来事が届く時刻が分からなければ `None`
    /// - 後: 次の出来事が届く時刻 @test(the_input_scenario_matches_windows)
    /// - 変える: self
    fn next_input(&mut self) -> Option<Instant>;
}
