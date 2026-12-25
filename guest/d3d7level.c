/*
 * Direct3D 7 のソフトウェアの装置の、段のある面から段を選ぶ規則と、カラーキーの透け方と、大きさの違う面の補間。
 */
#include "d3d7level.h"

int _fltused = 0;

static DWORD bits_of(float value) {
    return *(DWORD *)(void *)&value;
}

#define SIDE 64
/* 左上が (x, y) の、`side` 四方の遠近の無い四角。テクスチャの座標は行列 `turn` で画素から移す。 */
static void flat(float x, float y, float side, const float turn[4], float scale) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        float right = i % 2 != 0 ? side : 0.0f;
        float down = i / 2 != 0 ? side : 0.0f;
        corner(i, x + right, y + down, 1.0f, (right * turn[0] + down * turn[1]) * scale, (right * turn[2] + down * turn[3]) * scale);
    }
}

/* 赤と緑。描かれていなければ「.」。 */
static void pair(DWORD color) {
    if (color == EMPTY) {
        put(".");
        return;
    }
    digits(color >> 16 & 0xff);
    digits(color >> 8 & 0xff);
}

/* 描いて、`side` 四方の赤と緑を行ごとに書く。`step` 行おき。 */
static void picture(const char *name, DWORD value, DWORD side, DWORD step) {
    const BYTE *pixels;
    DWORD x;
    DWORD y;
    HRESULT hr = soft_draw(5, corners, 4);
    put(name);
    word("value", value);
    word("draw", (DWORD)hr);
    pixels = open_pixels(soft_target);
    for (y = 0; y < side; y += step) {
        put(" ");
        for (x = 0; x < side; x++) {
            pair(load(pixels + y * got[4] + x * 4, 4));
        }
    }
    close_pixels(soft_target);
    put("\r\n");
}

/* 倍率を少しずつ変えて、小さな四角を並べる。 */
static void scales(const char *name, const float turn[4], float unit) {
    float scale = 0.5f * unit;
    const BYTE *pixels;
    DWORD i;
    put(name);
    ((CLEAR)SLOT(soft_device, 10))(soft_device, 0, NULL, 1, EMPTY, 1.0f, 0);
    ((CALL1)SLOT(soft_device, 5))(soft_device);
    for (i = 0; i < 128; i++) {
        flat((float)(LONG)(i % 16 * 4), (float)(LONG)(i / 16 * 4), 4.0f, turn, scale);
        ((DRAW)SLOT(soft_device, 25))(soft_device, 5, 0x1c4, corners, 4, 0);
        scale *= 1.0546875f;
    }
    ((CALL1)SLOT(soft_device, 6))(soft_device);
    pixels = open_pixels(soft_target);
    for (i = 0; i < 128; i++) {
        put(" ");
        pair(load(pixels + i / 16 * 4 * got[4] + i % 16 * 16, 4));
    }
    close_pixels(soft_target);
    put("\r\n");
}

static void deep(DWORD which, float side, float scale) {
    deep_at(0.0f, 0.0f, which, side, scale);
}

static void levels(void) {
    static const float TURNS[6][4] = {
        {1, 0, 0, 1}, {1, 0, 0, 0.125f}, {0.125f, 0, 0, 1}, {0.75f, 0.75f, -0.75f, 0.75f}, {0, 1, -1, 0}, {1, 1, 0, 0.5f},
    };
    static const char *const NAMES[6] = {"even", "across", "down", "turned", "quarter", "skewed"};
    static const float BIASES[6] = {-2.0f, -0.5f, 0.25f, 0.5f, 1.0f, 3.0f};
    void *chain[LEVELS];
    DWORD i;
    DWORD mode;
    DWORD size;
    for (size = 0; size < 3; size++) {
        DWORD count = size == 2 ? 7 : 9;
        open_levels(chain, count, size == 2 ? 64 : 256, size == 1 ? 32 : 256);
        use(chain[0]);
        stage(1, 2);
        for (mode = 3; mode >= 2; mode--) {
            word("mode", mode);
            put("\r\n");
            stage(18, mode);
            for (i = 0; i < (mode == 3 && size == 0 ? 6u : 3u); i++) {
                scales(NAMES[i], TURNS[i], 1.0f / 256.0f);
            }
            for (i = 0; i < 6; i++) {
                deep(i, 16.0f, 1.0f);
                picture("deep", i, 16, 1);
                if (size == 0) {
                    deep(i, 16.0f, 0.125f);
                    picture("near", i, 16, 1);
                }
            }
        }
        if (size == 0) {
            stage(18, 3);
            for (i = 0; i < 3; i++) {
                deep(i * 2, 64.0f, 4.0f);
                picture("long", i * 2, 64, 7);
            }
            for (i = 0; i < 6; i++) {
                word("bias", (DWORD)stage(19, bits_of(BIASES[i])));
                scales("even", TURNS[0], 1.0f / 256.0f);
                deep(0, 16.0f, 1.0f);
                picture("deep", i, 16, 3);
            }
            stage(19, 0);
            for (i = 1; i < 4; i++) {
                word("most", (DWORD)stage(20, i * 2));
                scales("even", TURNS[0], 1.0f / 256.0f);
            }
            stage(20, 0);
        }
        stage(18, 1);
        use(NULL);
        close_levels(chain, count);
    }
}

/* 透けない透明さの下限を、画素の位置ごとに求める。`op` は透明さの演算、`factor` は混ぜる一定の色。 */
static void holes(void *surface, DWORD op, DWORD factor, DWORD diffuse) {
    static const float UNIT[4] = {1, 0, 0, 1};
    const BYTE *pixels;
    DWORD key[2] = {1, 1};
    DWORD i;
    DWORD cell;
    ((CALL3)SLOT(surface, 29))(surface, (void *)8, key);
    use(surface);
    stage(1, 2);
    stage(4, op);
    stage(6, 3);
    set(60, factor);
    set(41, 1);
    flat(0.0f, 0.0f, 64.0f, UNIT, 1.0f / 64.0f);
    for (i = 0; i < 4; i++) {
        corners[i].diffuse = diffuse;
    }
    word("holes", op);
    word("draw", (DWORD)soft_draw(5, corners, 4));
    pixels = open_pixels(soft_target);
    for (cell = 0; cell < 16; cell++) {
        DWORD least = 256;
        DWORD seen = 0;
        for (i = 0; i < 256; i++) {
            DWORD y = i / 16 * 4 + cell / 4;
            DWORD x = i % 16 * 4 + cell % 4;
            if (load(pixels + y * got[4] + x * 4, 4) != EMPTY) {
                least = least < i ? least : i;
                seen++;
            }
        }
        put(" ");
        digits(least >> 8);
        digits(least & 0xff);
        put(":");
        digits(seen >> 8);
        digits(seen & 0xff);
    }
    close_pixels(soft_target);
    put("\r\n");
    set(41, 0);
    stage(4, 2);
    stage(6, 1);
    use(NULL);
}

static void stipple(void) {
    static const struct form FORM = IS_ARGB32;
    void *surface = made(&FORM, TEXTURE | SYSTEM, 64, 64);
    BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    for (y = 0; y < 64; y++) {
        for (x = 0; x < 64; x++) {
            store(pixels + y * got[4] + x * 4, 4, (x / 4 + y / 4 * 16) << 24 | 0xffffffu);
        }
    }
    close_pixels(surface);
    holes(surface, 2, 0, 0xffffffffu);
    holes(surface, 3, 0x80000000u, 0xffffffffu);
    holes(surface, 3, 0, 0xffffffffu);
    holes(surface, 4, 0x80000000u, 0xffffffffu);
    holes(surface, 1, 0, 0x40ffffffu);
    release(surface);
}

/* 大きさの違う面を、画素の間で少しずつずらして補間する。 */
static void smooth(void) {
    static const struct form FORM = IS_RGB32;
    static const DWORD SIZES[10][2] = {{1, 1}, {2, 2}, {8, 8}, {16, 16}, {64, 64}, {256, 4}, {4, 256}, {1024, 2}, {2, 1024}, {16, 2}};
    static const float STEPS[4] = {0.109375f, 0.0f, 0.0f, 0.140625f};
    DWORD i;
    DWORD k;
    DWORD x;
    DWORD y;
    stage(1, 2);
    stage(16, 2);
    for (i = 0; i < 10; i++) {
        DWORD wide = SIZES[i][0];
        DWORD high = SIZES[i][1];
        void *surface = made(&FORM, TEXTURE | SYSTEM, wide, high);
        BYTE *pixels = open_pixels(surface);
        for (y = 0; y < high; y++) {
            for (x = 0; x < wide; x++) {
                DWORD mixed = (x + 1) * 0x9e3779b1u ^ (y + 1) * 0x85ebca6bu;
                store(pixels + y * got[4] + x * 4, 4, (mixed ^ mixed >> 15) & 0xffffffu);
            }
        }
        close_pixels(surface);
        use(surface);
        word("wide", wide);
        word("high", high);
        flat(0.0f, 0.0f, 16.0f, STEPS, 1.0f);
        for (k = 0; k < 4; k++) {
            corners[k].u = (corners[k].u + 0.3f) / (float)(LONG)wide + 0.25f;
            corners[k].v = (corners[k].v + 0.7f) / (float)(LONG)high + 0.5f;
        }
        soft_draw(5, corners, 4);
        soft_dump(soft_target, 16, 4, EMPTY);
        put("\r\n");
        use(NULL);
        release(surface);
    }
    stage(16, 1);
}

static void device(const GUID *kind) {
    soft_kind = kind;
    soft_open(SIDE, 0);
    stipple();
    smooth();
    levels();
    soft_close();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7level: start\r\n");
    soft_begin();
    device(&SOFT_RGB);
    put("mmx\r\n");
    device(&SOFT_MMX);
    soft_end();
    put("d3d7level: exit\r\n");
    ExitProcess(42);
}
