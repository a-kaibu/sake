//! 立体の設定 (描き方・法線・向き)。

/// gluQuadricDrawStyle の描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawStyle {
    /// GLU_POINT。
    Point,
    /// GLU_LINE。
    Line,
    /// GLU_FILL。
    Fill,
    /// GLU_SILHOUETTE。
    Silhouette,
}

/// gluQuadricNormals の法線の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Normals {
    /// GLU_SMOOTH。
    Smooth,
    /// GLU_FLAT。
    Flat,
    /// GLU_NONE。
    None,
}

/// gluQuadricOrientation の法線の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    /// GLU_OUTSIDE。
    Outside,
    /// GLU_INSIDE。
    Inside,
}

impl DrawStyle {
    /// GL の番号の描き方。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` @test(unknown_numbers_are_refused)
    /// - 後: [`DrawStyle::number`] の逆 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            100_010 => Some(DrawStyle::Point),
            100_011 => Some(DrawStyle::Line),
            100_012 => Some(DrawStyle::Fill),
            100_013 => Some(DrawStyle::Silhouette),
            _ => None,
        }
    }

    /// GL の番号。
    ///
    /// # 契約
    /// - 後: 100010 から 100013 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            DrawStyle::Point => 100_010,
            DrawStyle::Line => 100_011,
            DrawStyle::Fill => 100_012,
            DrawStyle::Silhouette => 100_013,
        }
    }
}

impl Normals {
    /// GL の番号の作り方。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` @test(unknown_numbers_are_refused)
    /// - 後: [`Normals::number`] の逆 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            100_000 => Some(Normals::Smooth),
            100_001 => Some(Normals::Flat),
            100_002 => Some(Normals::None),
            _ => None,
        }
    }

    /// GL の番号。
    ///
    /// # 契約
    /// - 後: 100000 から 100002 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Normals::Smooth => 100_000,
            Normals::Flat => 100_001,
            Normals::None => 100_002,
        }
    }
}

impl Orientation {
    /// GL の番号の向き。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None` @test(unknown_numbers_are_refused)
    /// - 後: [`Orientation::number`] の逆 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            100_020 => Some(Orientation::Outside),
            100_021 => Some(Orientation::Inside),
            _ => None,
        }
    }

    /// GL の番号。
    ///
    /// # 契約
    /// - 後: 100020 か 100021 @test(the_numbers_round_trip)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Orientation::Outside => 100_020,
            Orientation::Inside => 100_021,
        }
    }
}
