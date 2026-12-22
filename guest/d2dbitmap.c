/*
 * Direct2D のビットマップ (ID2D1Bitmap) の縦断シナリオ。
 *
 * 作るときの大きさ・形式・一行のバイト数・一インチの点の数の答え、読む方法の答え、照会、参照の数、写す方法の答えを書く。
 */
#include "d2dtarget.h"

static void *target;
static DWORD pixels[64];

static void bitmap_state(const char *name, void *bitmap) {
    DWORD got[4];
    put(name);
    put("\r\n");
    structure("  size", bitmap, BITMAP_GET_SIZE, 2);
    structure("  pixels", bitmap, BITMAP_GET_PIXEL_SIZE, 2);
    structure("  format", bitmap, BITMAP_GET_PIXEL_FORMAT, 2);
    fill(got, 4);
    SLOT(CALL2, bitmap, BITMAP_GET_DPI)(bitmap, (DWORD)&got[0], (DWORD)&got[1]);
    words("  dpi", got, 3);
}

static void *bitmap_new(const char *name, DWORD width, DWORD height, const DWORD *data, DWORD pitch, const DWORD *properties) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL6, target, TARGET_CREATE_BITMAP)(target, width, height, (DWORD)data, pitch, (DWORD)properties, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

/* 作れたら値を書いて放す。 */
static void tried(const char *name, DWORD width, DWORD height, const DWORD *data, DWORD pitch, const DWORD *properties) {
    void *made = bitmap_new(name, width, height, data, pitch, properties);
    if (made != NULL) {
        bitmap_state("bitmap.get", made);
        release_line("bitmap.release", made);
    }
}

static void creations(void) {
    static const DWORD plain[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD formats[] = {0, 2, 10, 11, 24, 28, 29, 49, 61, 65, 71, 87, 88, 91};
    static const DWORD dots[][2] = {{DOTS96, DOTS96}, {DOTS144, DOTS120}, {ZERO, DOTS96}, {DOTS96, ZERO}, {MINUS, MINUS}, {NAN, NAN}, {ENDLESS, ENDLESS}, {ONE, HUGE}};
    static const DWORD sizes[][2] = {{0, 0}, {0, 4}, {4, 0}, {1, 1}, {16384, 1}, {16385, 1}, {1, 16384}, {1, 16385}, {0xFFFFFFFFu, 1}};
    static const DWORD pitches[] = {0, 1, 15, 16, 17, 18, 20, 32};
    DWORD properties[4], i, k;
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        words("size", sizes[i], 2);
        tried("bitmap", sizes[i][0], sizes[i][1], NULL, 0, plain);
    }
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
        for (k = 0; k < 5; k++) {
            properties[0] = formats[i];
            properties[1] = k;
            properties[2] = 0;
            properties[3] = 0;
            words("format", properties, 2);
            tried("bitmap", 4, 2, NULL, 0, properties);
        }
    }
    properties[0] = BGRA;
    properties[1] = PREMULTIPLIED;
    for (i = 0; i < sizeof dots / sizeof dots[0]; i++) {
        properties[2] = dots[i][0];
        properties[3] = dots[i][1];
        words("dots", dots[i], 2);
        tried("bitmap", 40, 20, NULL, 0, properties);
    }
    for (i = 0; i < sizeof pitches / sizeof pitches[0]; i++) {
        line("pitch", pitches[i]);
        tried("bitmap", 4, 2, pixels, pitches[i], plain);
        tried("bitmap.empty", 4, 2, NULL, pitches[i], plain);
    }
    /* 一行だけなら一行のバイト数を見るか。 */
    tried("bitmap.single", 4, 1, pixels, 0, plain);
    /* 誤りが重なるとき、どれを先に見るか。 */
    {
        static const DWORD mixed[][7] = {
            {4, 2, 0, BGRA, 2, MINUS, MINUS}, {0xFFFFFFFFu, 2, 0, BGRA, 2, 0, 0}, {0xFFFFFFFFu, 2, 0, BGRA, 1, MINUS, MINUS}, {4, 2, 1, BGRA, 2, 0, 0}, {4, 2, 1, BGRA, 1, MINUS, MINUS},
            {0xFFFFFFFFu, 2, 1, BGRA, 1, 0, 0}, {8388608, 1, 0, BGRA, 1, 0, 0}, {8388609, 1, 0, BGRA, 1, 0, 0}, {0x80000000u, 1, 0, BGRA, 1, 0, 0}, {0, 4, 1, BGRA, 1, 0, 0},
        };
        for (i = 0; i < sizeof mixed / sizeof mixed[0]; i++) {
            void *made = UNTOUCHED;
            DWORD hr;
            words("mixed", mixed[i], 7);
            hr = SLOT(CALL6, target, TARGET_CREATE_BITMAP)(target, mixed[i][0], mixed[i][1], mixed[i][2] ? (DWORD)pixels : 0, 0, (DWORD)&mixed[i][3], (DWORD)&made);
            made_line("mixed.bitmap", hr, &made);
            if (hr == 0) {
                release_line("mixed.release", made);
            }
        }
    }
    /* 描画先の一インチの点の数を継ぐか。 */
    SLOT(CALL2, target, TARGET_SET_DPI)(target, DOTS144, DOTS120);
    tried("bitmap.inherit", 40, 20, NULL, 0, plain);
    SLOT(CALL2, target, TARGET_SET_DPI)(target, ZERO, ZERO);
}

static void copies(void) {
    static const DWORD plain[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD ignored[4] = {BGRA, 3, 0, 0};
    static const DWORD places[][4] = {
        {0, 0, 4, 4}, {1, 1, 3, 3}, {0, 0, 5, 4}, {0, 0, 4, 5}, {2, 2, 2, 2}, {3, 3, 1, 1}, {4, 4, 4, 4}, {5, 0, 6, 1}, {0xFFFFFFFFu, 0, 1, 1},
    };
    static const DWORD pitches[] = {0, 7, 8, 15, 16};
    static const DWORD points[][2] = {{0, 0}, {1, 1}, {4, 4}, {0xFFFFFFFFu, 0}};
    void *bitmap = bitmap_new("copy.to", 4, 4, pixels, 16, plain);
    void *from = bitmap_new("copy.from", 4, 4, pixels, 16, plain);
    void *other = bitmap_new("copy.ignored", 4, 4, pixels, 16, ignored);
    DWORD i, k;
    for (i = 0; i < sizeof places / sizeof places[0]; i++) {
        words("place", places[i], 4);
        for (k = 0; k < sizeof pitches / sizeof pitches[0]; k++) {
            line("memory", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_MEMORY)(bitmap, (DWORD)places[i], (DWORD)pixels, pitches[k]));
        }
        line("bitmap", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_BITMAP)(bitmap, 0, (DWORD)from, (DWORD)places[i]));
        for (k = 0; k < sizeof points / sizeof points[0]; k++) {
            line("bitmap.point", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_BITMAP)(bitmap, (DWORD)points[k], (DWORD)from, (DWORD)places[i]));
        }
        line("target", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_RENDER_TARGET)(bitmap, 0, (DWORD)target, (DWORD)places[i]));
    }
    line("memory.whole", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_MEMORY)(bitmap, 0, (DWORD)pixels, 16));
    line("memory.whole.short", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_MEMORY)(bitmap, 0, (DWORD)pixels, 15));
    line("bitmap.whole", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_BITMAP)(bitmap, 0, (DWORD)from, 0));
    line("bitmap.itself", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_BITMAP)(bitmap, 0, (DWORD)bitmap, 0));
    line("bitmap.ignored", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_BITMAP)(bitmap, 0, (DWORD)other, 0));
    line("target.whole", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_RENDER_TARGET)(bitmap, 0, (DWORD)target, 0));
    begin(target);
    line("target.drawing", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_RENDER_TARGET)(bitmap, 0, (DWORD)target, 0));
    line("target.drawing.end", end(target));
    faces("bitmap", bitmap);
    owned("bitmap", bitmap);
    line("bitmap.target.refs", references(target));
    release_line("copy.to.release", bitmap);
    release_line("copy.from.release", from);
    release_line("copy.ignored.release", other);
}

/* 描く方法の答えは BeginDraw と EndDraw の間に溜まる。 */
static void draws(void) {
    static const DWORD plain[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD place[4] = {ZERO, ZERO, TEN, TEN};
    static const DWORD opacities[] = {ZERO, ONE, TWO, MINUS, NAN};
    void *bitmap = bitmap_new("draw", 4, 4, pixels, 16, plain);
    void *second = target_new();
    void *child = UNTOUCHED, *inner = UNTOUCHED;
    DWORD i;
    for (i = 0; i < 4; i++) {
        begin(target);
        SLOT(CALL5, target, TARGET_DRAW_BITMAP)(target, (DWORD)bitmap, (DWORD)place, ONE, i == 3 ? 0xFFFFFFFFu : i, 0);
        line("draw.mode", i);
        line("draw.mode.end", end(target));
    }
    for (i = 0; i < sizeof opacities / sizeof opacities[0]; i++) {
        begin(target);
        SLOT(CALL5, target, TARGET_DRAW_BITMAP)(target, (DWORD)bitmap, 0, opacities[i], 0, (DWORD)place);
        line("draw.opacity", opacities[i]);
        line("draw.opacity.end", end(target));
    }
    begin(second);
    SLOT(CALL5, second, TARGET_DRAW_BITMAP)(second, (DWORD)bitmap, 0, ONE, 0, 0);
    line("draw.far", end(second));
    SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 0, (DWORD)&child);
    SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&inner);
    begin(target);
    SLOT(CALL5, target, TARGET_DRAW_BITMAP)(target, (DWORD)inner, 0, ONE, 0, 0);
    line("draw.child", end(target));
    begin(child);
    SLOT(CALL5, child, TARGET_DRAW_BITMAP)(child, (DWORD)inner, 0, ONE, 0, 0);
    line("draw.itself", end(child));
    begin(child);
    begin(target);
    SLOT(CALL5, target, TARGET_DRAW_BITMAP)(target, (DWORD)inner, 0, ONE, 0, 0);
    line("draw.child.drawing", end(target));
    line("draw.child.drawing.end", end(child));
    release_line("inner.release", inner);
    release_line("child.release", child);
    release_line("second.release", second);
    release_line("draw.release", bitmap);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dbitmap");
    for (i = 0; i < 64; i++) {
        pixels[i] = 0xFF000000u | (i * 0x030201u);
    }
    target = target_new();
    creations();
    copies();
    draws();
    release_line("target.release", target);
    target_end("d2dbitmap");
    ExitProcess(42);
}
