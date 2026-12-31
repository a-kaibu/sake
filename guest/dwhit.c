/*
 * DirectWrite の文字のレイアウトの、当たり判定 (HitTestPoint・HitTestTextPosition・HitTestTextRange) と折り返しの要る最小の幅
 * (DetermineMinWidth) のゲスト。書体は MS ゴシック。
 *
 * - min: 文字列・折り返しの方法ごとの DetermineMinWidth。
 * - pos: 文字列・レイアウトの形ごとに、位置と前後の別ごとの点と当たりの寸法。
 * - point: 格子の点ごとの、後ろ側か・中か・当たりの寸法。
 * - range: 範囲ごとの当たりの寸法の列。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *POINTFN)(void *self, DWORD x, DWORD y, DWORD *trailing, DWORD *inside, DWORD *metrics);
typedef HRESULT(WINAPI *POSITIONFN)(void *self, DWORD position, DWORD trailing, DWORD *x, DWORD *y, DWORD *metrics);
typedef HRESULT(WINAPI *RANGEFN)(void *self, DWORD position, DWORD length, DWORD x, DWORD y, DWORD *metrics, DWORD room, DWORD *count);

/* 幅・読む向き・寄せ・段落の寄せ。 */
typedef struct {
    DWORD width, wrapping, reading, align, paragraph;
} Shape;
static const Shape SHAPES[] = {
    {0x447a0000u, 0, 0, 0, 0}, {0x42480000u, 0, 0, 0, 0}, {0x42c80000u, 0, 0, 1, 1}, {0x42c80000u, 0, 0, 2, 2}, {0x42c80000u, 0, 1, 0, 0}, {0x42c80000u, 0, 0, 3, 0}, {0x42200000u, 1, 0, 0, 0},
};
static const DWORD ACROSS[] = {0xc0a00000u, 0x3f800000u, 0x40a00000u, 0x41a00000u, 0x42040000u, 0x42480000u, 0x42c80000u, 0x43480000u};
static const DWORD DOWN[] = {0xc0a00000u, 0x41200000u, 0x41a00000u, 0x42200000u, 0x43160000u};

static void *shaped(const Sample *sample, void *format, const Shape *shape) {
    void *got = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, sample->units, sample->length, format, shape->width, 0x42c80000u, &got);
    SLOT(got, 5, SETFN)(got, shape->wrapping);
    SLOT(got, 6, SETFN)(got, shape->reading);
    SLOT(got, 3, SETFN)(got, shape->align);
    SLOT(got, 4, SETFN)(got, shape->paragraph);
    return got;
}

static void label(const char *what, const Sample *sample, DWORD shape) {
    add(what);
    add(" ");
    add(sample->name);
    add_field(" ", shape);
}

/* 当たりの寸法の 9 語 (位置・長さ・左・上・幅・高さ・階層・文字か・切り詰めたか)。 */
static void add_hit(const DWORD *m) {
    add_field(" ", m[0]);
    add_field("+", m[1]);
    add(" ");
    add_words(m + 2, 4);
    add_field(" ", m[6]);
    add_field("/", m[7]);
    add_field("/", m[8]);
}

static void minimum(const Sample *sample, void *format) {
    DWORD wrapping;
    void *layout = shaped(sample, format, &SHAPES[1]);
    label("min", sample, 0);
    for (wrapping = 0; wrapping < 5; wrapping++) {
        DWORD width = MARK;
        HRESULT hr;
        SLOT(layout, 5, SETFN)(layout, wrapping);
        hr = SLOT(layout, 63, OUTFN)(layout, &width);
        add(" ");
        add_hex((DWORD)hr, 8);
        add("/");
        add_hex(width, 8);
    }
    flush();
    release(layout);
}

static void positions(const Sample *sample, void *format, DWORD shape) {
    void *layout = shaped(sample, format, &SHAPES[shape]);
    DWORD position, trailing;
    for (position = 0; position <= sample->length + 1; position++) {
        label("pos", sample, shape);
        add_field(" ", position);
        for (trailing = 0; trailing < 2; trailing++) {
            DWORD x = MARK, y = MARK, m[9] = {MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK};
            HRESULT hr = SLOT(layout, 65, POSITIONFN)(layout, position, trailing, &x, &y, m);
            add(" ");
            add_hex((DWORD)hr, 8);
            add(" ");
            add_hex(x, 8);
            add(",");
            add_hex(y, 8);
            add_hit(m);
        }
        flush();
    }
    release(layout);
}

static void points(const Sample *sample, void *format, DWORD shape) {
    void *layout = shaped(sample, format, &SHAPES[shape]);
    DWORD i, k;
    for (k = 0; k < COUNT(DOWN); k++) {
        for (i = 0; i < COUNT(ACROSS); i++) {
            DWORD trailing = MARK, inside = MARK, m[9] = {MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK};
            HRESULT hr = SLOT(layout, 64, POINTFN)(layout, ACROSS[i], DOWN[k], &trailing, &inside, m);
            label("point", sample, shape);
            add_field(" ", i);
            add_field(",", k);
            add(" ");
            add_hex((DWORD)hr, 8);
            add_field(" ", trailing);
            add_field("/", inside);
            add_hit(m);
            flush();
        }
    }
    release(layout);
}

static void ranged(const Sample *sample, void *format, DWORD shape, DWORD position, DWORD length, DWORD room) {
    static DWORD m[32][9];
    void *layout = shaped(sample, format, &SHAPES[shape]);
    DWORD count = MARK, i;
    HRESULT hr = SLOT(layout, 66, RANGEFN)(layout, position, length, 0x41200000u, 0x41a00000u, m[0], room, &count);
    label("range", sample, shape);
    add_field(" ", position);
    add_field("+", length);
    add_field(" room=", room);
    add(" ");
    add_hex((DWORD)hr, 8);
    add_field(" count=", count);
    for (i = 0; hr == 0 && i < count && i < room; i++) {
        add(" |");
        add_hit(m[i]);
    }
    flush();
    release(layout);
}


typedef HRESULT(WINAPI *RANGEDFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *NAMEDFN)(void *self, const WCHAR *name, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN)(void *self, DWORD leading, DWORD trailing, DWORD advance, DWORD start, DWORD length);
typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);

static const WCHAR S_STYLED[] = {'A', 'b', ' ', 'c', 'd', 'e', 'f', ' ', 'g', 'h', ' ', 'i'};
static const Sample STYLED = SAMPLE("styled", S_STYLED);
static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const DWORD EDGES_X[] = {0xbf800000u, 0x80000000u, 0x00000000u, 0x407fffffu, 0x40800000u, 0x40ffffffu, 0x41000000u, 0x41400000u, 0x421fffffu, 0x42200000u, 0x423fffffu, 0x42400000u, 0x42efffffu, 0x42f00000u};
static const DWORD EDGES_Y[] = {0x00000000u, 0x417fffffu, 0x41800000u, 0x41ffffffu, 0x42000000u, 0x423fffffu, 0x42400000u};

/* 装飾を変えた形 `which` のレイアウト。 */
static void *varied(const Sample *sample, void *format, DWORD which, DWORD width) {
    static const DWORD CHARACTER[3] = {1, 0, 0}, WORD_[3] = {2, 0, 0};
    void *got = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, sample->units, sample->length, format, width, 0x42c80000u, &got);
    switch (which) {
    case 0:
        SLOT(got, 35, RANGEDFN)(got, 0x42000000u, 3, 2);
        break;
    case 1:
        SLOT(got, 31, NAMEDFN)(got, SEGOE, 3, 4);
        break;
    case 2:
        SLOT(got, 36, RANGEDFN)(got, 1, 1, 3);
        SLOT(got, 37, RANGEDFN)(got, 1, 5, 2);
        SLOT(got, 32, RANGEDFN)(got, 700, 8, 2);
        break;
    case 3:
        SLOT(got, 69, SPACEDFN)(got, 0x40000000u, 0x40400000u, 0, 0, 100);
        break;
    case 4:
        SLOT(got, 10, THREEFN)(got, 1, 0x41f00000u, 0x41a00000u);
        break;
    case 5:
        SLOT(got, 5, SETFN)(got, 1);
        SLOT(got, 9, TRIMFN)(got, CHARACTER, NULL);
        break;
    case 6:
        SLOT(got, 5, SETFN)(got, 1);
        SLOT(got, 9, TRIMFN)(got, WORD_, NULL);
        break;
    default:
        break;
    }
    return got;
}

static void probe_layout(const Sample *sample, void *layout, DWORD which) {
    DWORD position, trailing, width = MARK, i;
    static DWORD m[32][9];
    label("lay", sample, which);
    add(" min=");
    add_hex((DWORD)SLOT(layout, 63, OUTFN)(layout, &width), 8);
    add("/");
    add_hex(width, 8);
    metrics_and_lines("", layout);
    clusters("lay", layout);
    for (position = 0; position <= sample->length; position++) {
        label("vpos", sample, which);
        add_field(" ", position);
        for (trailing = 0; trailing < 2; trailing++) {
            DWORD x = MARK, y = MARK, h[9] = {MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK};
            HRESULT hr = SLOT(layout, 65, POSITIONFN)(layout, position, trailing, &x, &y, h);
            add(" ");
            add_hex((DWORD)hr, 8);
            add(" ");
            add_hex(x, 8);
            add(",");
            add_hex(y, 8);
            add_hit(h);
        }
        flush();
    }
    for (position = 0; position < 4; position++) {
        DWORD count = MARK;
        const DWORD from = position * 2, length = position == 0 ? sample->length : 3;
        HRESULT hr = SLOT(layout, 66, RANGEFN)(layout, from, length, 0, 0, m[0], 32, &count);
        label("vrange", sample, which);
        add_field(" ", from);
        add_field("+", length);
        add(" ");
        add_hex((DWORD)hr, 8);
        add_field(" count=", count);
        for (i = 0; hr == 0 && i < count && i < 32; i++) {
            add(" |");
            add_hit(m[i]);
        }
        flush();
    }
    release(layout);
}

static void edges(const Sample *sample, void *format, DWORD width) {
    void *layout = varied(sample, format, 100, width);
    DWORD i, k;
    for (k = 0; k < COUNT(EDGES_Y); k++) {
        for (i = 0; i < COUNT(EDGES_X); i++) {
            DWORD trailing = MARK, inside = MARK, m[9] = {MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK};
            HRESULT hr = SLOT(layout, 64, POINTFN)(layout, EDGES_X[i], EDGES_Y[k], &trailing, &inside, m);
            label("edge", sample, width == 0x447a0000u);
            add_field(" ", i);
            add_field(",", k);
            add(" ");
            add_hex((DWORD)hr, 8);
            add_field(" ", trailing);
            add_field("/", inside);
            add_hit(m);
            flush();
        }
    }
    release(layout);
}

/* 文字のまとまりの途中で始まり終わる範囲。 */
static void inside_clusters(void *format) {
    const Sample *sample = &SAMPLES[16];
    DWORD from, length, i;
    for (from = 0; from < 8; from++) {
        for (length = 0; length < 5; length++) {
            ranged(sample, format, 0, from, length, 32);
        }
    }
    for (i = 0; i < 1; i++) {
        probe_layout(sample, varied(sample, format, 100, 0x447a0000u), 100);
    }
}


typedef HRESULT(WINAPI *INLINEFN)(void *self, void *object, DWORD start, DWORD length);

/* 据える行の中のオブジェクトと切り詰めの印。呼び出しは書かず、決まった寸法を答える。 */
typedef struct {
    const void *const *methods;
    DWORD width, height, baseline, references;
} Object;
static HRESULT WINAPI object_query(Object *self, const GUID *iid, void **got) {
    (void)self;
    (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI object_add_ref(Object *self) {
    return ++self->references;
}
static DWORD WINAPI object_release(Object *self) {
    return --self->references;
}
static HRESULT WINAPI object_draw(Object *self, void *context, void *renderer, DWORD x, DWORD y, BOOL sideways, BOOL right_to_left, void *effect) {
    (void)self, (void)context, (void)renderer, (void)x, (void)y, (void)sideways, (void)right_to_left, (void)effect;
    return 0;
}
static HRESULT WINAPI object_metrics(Object *self, DWORD *metrics) {
    metrics[0] = self->width;
    metrics[1] = self->height;
    metrics[2] = self->baseline;
    metrics[3] = 0;
    return 0;
}
static HRESULT WINAPI object_overhang(Object *self, DWORD *overhang) {
    (void)self;
    overhang[0] = overhang[1] = overhang[2] = overhang[3] = 0;
    return 0;
}
static HRESULT WINAPI object_breaks(Object *self, DWORD *before, DWORD *after) {
    (void)self;
    *before = 0;
    *after = 0;
    return 0;
}
static const void *const OBJECT[] = {(const void *)object_query, (const void *)object_add_ref, (const void *)object_release, (const void *)object_draw, (const void *)object_metrics, (const void *)object_overhang, (const void *)object_breaks};
static Object placed_object = {OBJECT, 0x41c80000u, 0x42200000u, 0x41f00000u, 1};
static Object sign_object = {OBJECT, 0x41200000u, 0x41a00000u, 0x41700000u, 1};

static const WCHAR S_LINES[] = {'a', 'b', ' ', 'c', 'd', '\n', 'e', 'f', '/', 'g', 'h', ' ', 'i', 'j', '\n', 'k'};
static const Sample LINES = SAMPLE("lines", S_LINES);

/* 切り詰め・オブジェクト・大きさの違う形 `which`。 */
static void *special(const Sample *sample, void *format, DWORD which) {
    DWORD trim[3] = {1, 0, 0};
    void *got = NULL;
    const DWORD width = which < 6 || which > 9 ? 0x447a0000u : 0x42200000u;
    SLOT(factory, 18, LAYOUTFN)(factory, sample->units, sample->length, format, width, which == 9 ? 0x42100000u : which == 11 ? 0x41a00000u : 0x43160000u, &got);
    switch (which) {
    case 0:
        SLOT(got, 39, INLINEFN)(got, &placed_object, 3, 2);
        break;
    case 1:
        SLOT(got, 35, RANGEDFN)(got, 0x42000000u, 15, 1);
        break;
    case 2:
        SLOT(got, 35, RANGEDFN)(got, 0x42000000u, 14, 1);
        break;
    case 3:
        SLOT(got, 35, RANGEDFN)(got, 0x42000000u, 5, 1);
        break;
    case 4:
        SLOT(got, 4, SETFN)(got, 1);
        SLOT(got, 3, SETFN)(got, 1);
        break;
    case 5:
        SLOT(got, 39, INLINEFN)(got, &placed_object, 0, 16);
        break;
    case 6:
        SLOT(got, 5, SETFN)(got, 1);
        SLOT(got, 9, TRIMFN)(got, trim, &sign_object);
        break;
    case 7:
        trim[1] = '/';
        trim[2] = 1;
        SLOT(got, 5, SETFN)(got, 1);
        SLOT(got, 9, TRIMFN)(got, trim, NULL);
        break;
    case 8:
        trim[1] = '/';
        trim[2] = 1;
        SLOT(got, 5, SETFN)(got, 1);
        SLOT(got, 9, TRIMFN)(got, trim, &sign_object);
        break;
    case 10:
        SLOT(got, 39, INLINEFN)(got, &placed_object, 6, 2);
        break;
    case 11:
        SLOT(got, 9, TRIMFN)(got, trim, &sign_object);
        break;
    default:
        SLOT(got, 5, SETFN)(got, 1);
        SLOT(got, 9, TRIMFN)(got, trim, &sign_object);
        break;
    }
    return got;
}

static void special_points(const Sample *sample, void *format, DWORD which) {
    static const DWORD SPOTS_X[] = {0xbf800000u, 0x41200000u, 0x41d80000u, 0x420c0000u, 0x42200000u, 0x42480000u, 0x43160000u};
    static const DWORD SPOTS_Y[] = {0x3f800000u, 0x41a00000u, 0x42080000u, 0x42700000u, 0x43480000u};
    void *layout = special(sample, format, which);
    DWORD i, k;
    for (k = 0; k < COUNT(SPOTS_Y); k++) {
        for (i = 0; i < COUNT(SPOTS_X); i++) {
            DWORD trailing = MARK, inside = MARK, m[9] = {MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK};
            HRESULT hr = SLOT(layout, 64, POINTFN)(layout, SPOTS_X[i], SPOTS_Y[k], &trailing, &inside, m);
            label("spot", sample, which);
            add_field(" ", i);
            add_field(",", k);
            add(" ");
            add_hex((DWORD)hr, 8);
            add_field(" ", trailing);
            add_field("/", inside);
            add_hit(m);
            flush();
        }
    }
    release(layout);
}

void entry(void) {
    void *format;
    DWORD i, s, a, b;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwhit");
    format = gothic(0x41800000u);
    for (i = 0; i < COUNT(SAMPLES); i++) {
        minimum(&SAMPLES[i], format);
    }
    for (s = 0; s < COUNT(SHAPES); s++) {
        for (i = 0; i < COUNT(SAMPLES); i++) {
            const DWORD n = SAMPLES[i].length;
            if (s == 0 || i == 0 || i == 2 || i == 4 || (i == 14 && s != 4)) {
                positions(&SAMPLES[i], format, s);
                ranged(&SAMPLES[i], format, s, 0, n, 32);
                ranged(&SAMPLES[i], format, s, 1, n / 2, 32);
            }
        }
    }
    for (s = 0; s < COUNT(SHAPES); s++) {
        points(&SAMPLES[2], format, s);
        if (s == 0 || s == 4) {
            points(&SAMPLES[0], format, s);
            points(&SAMPLES[4], format, s);
        }
        if (s == 0) {
            points(&SAMPLES[14], format, s);
        }
        for (a = 0; a < 6; a++) {
            for (b = 0; b < 4; b++) {
                ranged(&SAMPLES[2], format, s, a * 3, b * 4, 32);
            }
        }
        ranged(&SAMPLES[2], format, s, 0, 0xffffffffu, 32);
        ranged(&SAMPLES[2], format, s, 100, 3, 32);
        ranged(&SAMPLES[2], format, s, 0, 15, 0);
        ranged(&SAMPLES[2], format, s, 0, 15, 1);
    }
    edges(&SAMPLES[2], format, 0x42480000u);
    inside_clusters(format);
    for (i = 0; i < 7; i++) {
        probe_layout(&STYLED, varied(&STYLED, format, i, i >= 5 ? 0x42700000u : 0x447a0000u), i);
    }
    for (i = 0; i < 12; i++) {
        probe_layout(&LINES, special(&LINES, format, i), 200 + i);
        special_points(&LINES, format, i);
    }
    release(format);
    put("dwhit: done\r\n");
    ExitProcess(42);
}
