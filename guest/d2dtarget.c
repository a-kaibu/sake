/*
 * Direct2D のウィンドウの描画先 (ID2D1HwndRenderTarget) と、それに合わせた描画先 (ID2D1BitmapRenderTarget) の縦断シナリオ。
 *
 * 作るときの値の組み合わせの答え、照会、参照の数、作った直後の状態、状態を変える方法と読む方法、大きさの変更を書く。
 */
#include "d2dtarget.h"

static void state(const char *name, void *target) {
    DWORD got[8];
    put(name);
    put("\r\n");
    structure("  format", target, TARGET_GET_PIXEL_FORMAT, 2);
    structure("  size", target, TARGET_GET_SIZE, 2);
    structure("  pixels", target, TARGET_GET_PIXEL_SIZE, 2);
    fill(got, 8);
    SLOT(CALL2, target, TARGET_GET_DPI)(target, (DWORD)&got[0], (DWORD)&got[1]);
    words("  dpi", got, 3);
}

static void more_state(void *target) {
    DWORD got[8];
    void *text = UNTOUCHED;
    line("  largest", SLOT(CALL0, target, TARGET_GET_MAXIMUM_BITMAP_SIZE)(target));
    fill(got, 8);
    SLOT(CALL1, target, TARGET_GET_TRANSFORM)(target, (DWORD)got);
    words("  transform", got, 7);
    line("  antialias", SLOT(CALL0, target, TARGET_GET_ANTIALIAS_MODE)(target));
    line("  text antialias", SLOT(CALL0, target, TARGET_GET_TEXT_ANTIALIAS_MODE)(target));
    SLOT(CALL1, target, TARGET_GET_TEXT_RENDERING_PARAMS)(target, (DWORD)&text);
    line("  text", kind_of(text));
    fill(got, 8);
    SLOT(CALL2, target, TARGET_GET_TAGS)(target, (DWORD)&got[0], (DWORD)&got[2]);
    words("  tags", got, 5);
}

static void made_with(const char *name, DWORD at, DWORD value, const DWORD *properties, const DWORD *place) {
    void *made;
    DWORD hr;
    put(name);
    put(" ");
    put_hex(at);
    put(" ");
    put_hex(value);
    hr = target_with(properties, place, &made);
    made_line("", hr, &made);
    if (hr == 0) {
        state(" made", made);
        SLOT(CALL0, made, TARGET_RELEASE)(made);
    }
}

static void creations(void) {
    static const struct {
        DWORD at, value;
    } fields[] = {
        {0, 1}, {0, 2}, {0, 3}, {0, 0xFFFFFFFFu},
        {3, DOTS96}, {4, DOTS96}, {3, MINUS}, {4, MINUS}, {3, NAN}, {3, ENDLESS},
        {5, 1}, {5, 2}, {5, 3}, {5, 4}, {5, 8}, {6, 1}, {6, 2}, {6, 3}, {6, 0x9100}, {6, 0xA000},
    };
    static const DWORD formats[] = {0, 2, 10, 28, 29, 61, 65, 87, 88, 91};
    static const DWORD dots[][2] = {{DOTS96, DOTS96}, {DOTS144, DOTS120}, {MINUS, MINUS}, {ONE, HUGE}, {NAN, NAN}, {ENDLESS, ENDLESS}};
    static const DWORD sizes[][2] = {{0, 0}, {0, 10}, {10, 0}, {1, 1}, {300, 200}, {8192, 1}, {16384, 1}, {16385, 1}, {0xFFFFFFFFu, 1}, {1, 0x80000000u}};
    static const DWORD presents[] = {1, 2, 3, 4, 8, 0xFFFFFFFFu};
    DWORD properties[7], place[4], i, k;
    for (i = 0; i < 7; i++) {
        properties[i] = 0;
    }
    place[0] = (DWORD)window;
    place[1] = 64;
    place[2] = 48;
    place[3] = 0;
    made_with("plain", 0, 0, properties, place);
    for (i = 0; i < sizeof fields / sizeof fields[0]; i++) {
        properties[fields[i].at] = fields[i].value;
        made_with("field", fields[i].at, fields[i].value, properties, place);
        properties[fields[i].at] = 0;
    }
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
        for (k = 0; k < 5; k++) {
            properties[1] = formats[i];
            properties[2] = k;
            made_with("format", formats[i], k, properties, place);
        }
    }
    properties[1] = 0;
    properties[2] = 0;
    for (i = 0; i < sizeof dots / sizeof dots[0]; i++) {
        properties[3] = dots[i][0];
        properties[4] = dots[i][1];
        made_with("dots", dots[i][0], dots[i][1], properties, place);
    }
    properties[3] = 0;
    properties[4] = 0;
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        place[1] = sizes[i][0];
        place[2] = sizes[i][1];
        made_with("size", sizes[i][0], sizes[i][1], properties, place);
    }
    place[1] = 64;
    place[2] = 48;
    for (i = 0; i < sizeof presents / sizeof presents[0]; i++) {
        place[3] = presents[i];
        made_with("present", 3, presents[i], properties, place);
    }
    place[3] = 0;
    place[0] = 0;
    made_with("window", 0, 0, properties, place);
    place[0] = 0x12345678u;
    made_with("window", 0, 1, properties, place);
    /* 誤りが重なるとき、どれを先に見るか。 */
    {
        static const DWORD mixed[][4] = {{88, 0, 64, 0}, {0, 4, 64, 0}, {0, 0, 0xFFFFFFFFu, 0}, {88, 0, 0xFFFFFFFFu, 0}, {0, 0, 64, 4}, {88, 0, 64, 4}, {0, 0, 0xFFFFFFFFu, 4}};
        for (i = 0; i < 7; i++) {
            properties[i] = 0;
        }
        for (i = 0; i < sizeof mixed / sizeof mixed[0]; i++) {
            for (k = 0; k < 2; k++) {
                properties[1] = mixed[i][0];
                properties[2] = mixed[i][1];
                place[0] = k == 0 ? (DWORD)window : 0;
                place[1] = mixed[i][2];
                place[2] = 48;
                place[3] = mixed[i][3];
                words("mixed", mixed[i], 4);
                made_with("mixed.target", k, 0, properties, place);
            }
        }
    }
}

/* 描く間に `slot` を呼び、終わりの答えを書く。 */
static void during(const char *name, void *target, DWORD slot, DWORD value) {
    begin(target);
    SLOT(CALL1, target, slot)(target, value);
    put(name);
    put(" ");
    put_hex(value);
    line("", end(target));
}

static void changes(void) {
    static const DWORD matrices[][6] = {
        {TWO, ZERO, ZERO, TWO, TEN, ONE}, {ZERO, ZERO, ZERO, ZERO, ZERO, ZERO}, {NAN, ONE, ENDLESS, ONE, MINUS, HUGE},
    };
    static const DWORD modes[] = {0, 1, 2, 3, 4, 0xFFFFFFFFu};
    static const DWORD dots[][2] = {
        {DOTS144, DOTS120}, {ZERO, ZERO}, {DOTS144, DOTS144}, {ZERO, DOTS96}, {DOTS96, ZERO}, {MINUS, MINUS}, {NAN, NAN}, {ENDLESS, ENDLESS}, {ONE, HUGE},
    };
    void *target = target_new();
    DWORD got[8], i;
    state("changes", target);
    more_state(target);
    for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
        begin(target);
        SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)matrices[i]);
        line("matrix.end", end(target));
        fill(got, 8);
        SLOT(CALL1, target, TARGET_GET_TRANSFORM)(target, (DWORD)got);
        words("matrix.get", got, 7);
    }
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++) {
        during("antialias", target, TARGET_SET_ANTIALIAS_MODE, modes[i]);
        line("antialias.get", SLOT(CALL0, target, TARGET_GET_ANTIALIAS_MODE)(target));
        during("text antialias", target, TARGET_SET_TEXT_ANTIALIAS_MODE, modes[i]);
        line("text antialias.get", SLOT(CALL0, target, TARGET_GET_TEXT_ANTIALIAS_MODE)(target));
    }
    for (i = 0; i < sizeof dots / sizeof dots[0]; i++) {
        begin(target);
        SLOT(CALL2, target, TARGET_SET_DPI)(target, dots[i][0], dots[i][1]);
        words("dots", dots[i], 2);
        line("dots.end", end(target));
        state("dots.get", target);
    }
    SLOT(CALL4, target, TARGET_SET_TAGS)(target, 1, 2, 3, 4);
    SLOT(CALL2, target, TARGET_GET_TAGS)(target, (DWORD)&got[0], (DWORD)&got[2]);
    words("tags", got, 4);
    release_line("changes.release", target);
}

static void resizes(void) {
    static const DWORD sizes[][2] = {{100, 80}, {0, 0}, {0, 5}, {5, 0}, {1, 1}, {16384, 1}, {16385, 1}, {0xFFFFFFFFu, 1}, {64, 48}};
    void *target = target_new();
    DWORD i;
    line("hwnd", (HWND)SLOT(CALL0, target, TARGET_GET_HWND)(target) == window);
    line("window state", SLOT(CALL0, target, TARGET_CHECK_WINDOW_STATE)(target));
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        words("resize", sizes[i], 2);
        line("resize.hr", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)sizes[i]));
        state("resize.get", target);
        begin(target);
        line("resize.end", end(target));
    }
    begin(target);
    line("resize.drawing", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)sizes[0]));
    line("resize.drawing.end", end(target));
    state("resize.drawing.get", target);
    release_line("resize.release", target);
}

static void supported(void) {
    DWORD properties[7], i, type;
    void *target = target_new();
    static const DWORD formats[][2] = {{0, 0}, {87, 1}, {87, 3}, {28, 1}, {65, 1}, {87, 2}};
    for (i = 0; i < 7; i++) {
        properties[i] = 0;
    }
    for (type = 0; type < 4; type++) {
        properties[0] = type;
        for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
            properties[1] = formats[i][0];
            properties[2] = formats[i][1];
            words("supported", properties, 3);
            line("supported.is", SLOT(CALL1, target, TARGET_IS_SUPPORTED)(target, (DWORD)properties));
        }
    }
    release_line("supported.release", target);
}

static void compatible(const char *name, void *parent, const DWORD *size, const DWORD *pixels, const DWORD *format, DWORD options) {
    void *made = UNTOUCHED, *bitmap = UNTOUCHED, *again = UNTOUCHED;
    DWORD hr = SLOT(CALL5, parent, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(parent, (DWORD)size, (DWORD)pixels, (DWORD)format, options, (DWORD)&made);
    made_line(name, hr, &made);
    if (hr != 0) {
        return;
    }
    state("compatible.get", made);
    made_line("compatible.bitmap", SLOT(CALL1, made, TARGET_GET_BITMAP)(made, (DWORD)&bitmap), &bitmap);
    if (kind_of(bitmap) == 1) {
        SLOT(CALL1, made, TARGET_GET_BITMAP)(made, (DWORD)&again);
        line("compatible.bitmap.same", bitmap == again);
        SLOT(CALL0, again, BITMAP_RELEASE)(again);
        structure("compatible.bitmap.size", bitmap, BITMAP_GET_SIZE, 2);
        structure("compatible.bitmap.pixels", bitmap, BITMAP_GET_PIXEL_SIZE, 2);
        structure("compatible.bitmap.format", bitmap, BITMAP_GET_PIXEL_FORMAT, 2);
        line("compatible.refs", references(made));
        release_line("compatible.release", made);
        release_line("compatible.bitmap.release", bitmap);
    } else {
        release_line("compatible.release", made);
    }
}

static void compatibles(void) {
    static const DWORD sizes[][2] = {{TEN, TWO}, {0x41240000u, 0x40066666u}, {ZERO, TEN}, {MINUS, TEN}, {NAN, TEN}, {HUGE, TEN}};
    static const DWORD pixels[][2] = {{20, 30}, {0, 30}, {30, 0}, {16384, 1}, {16385, 1}};
    static const DWORD formats[][2] = {{0, 0}, {87, 1}, {87, 3}, {87, 2}, {28, 1}, {65, 1}, {65, 0}, {88, 3}, {2, 1}, {0, 1}, {0, 3}, {28, 3}, {2, 3}, {65, 2}, {10, 1}, {91, 1}, {87, 4},
        {10, 3}, {91, 3}, {10, 2}, {11, 1}, {11, 3}, {24, 1}, {24, 3}, {29, 1}, {29, 3}, {49, 1}, {49, 3}, {61, 1}, {61, 3}, {71, 1}, {71, 3}, {65, 3}, {88, 1}, {28, 2}};
    static const DWORD options[] = {1, 2, 3, 0xFFFFFFFFu};
    void *parent = target_new();
    void *made = UNTOUCHED;
    DWORD i, k, pass;
    for (pass = 0; pass < 2; pass++) {
        line("compatible.pass", pass);
        compatible("compatible", parent, NULL, NULL, NULL, 0);
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
            words("compatible.size", sizes[i], 2);
            compatible("compatible", parent, sizes[i], NULL, NULL, 0);
        }
        for (i = 0; i < sizeof pixels / sizeof pixels[0]; i++) {
            words("compatible.pixels", pixels[i], 2);
            compatible("compatible", parent, NULL, pixels[i], NULL, 0);
        }
        for (i = 0; i < 3; i++) {
            for (k = 0; k < 2; k++) {
                words("compatible.both", sizes[i], 2);
                words("compatible.both", pixels[k], 2);
                compatible("compatible", parent, sizes[i], pixels[k], NULL, 0);
            }
        }
        SLOT(CALL2, parent, TARGET_SET_DPI)(parent, DOTS144, DOTS120);
    }
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
        words("compatible.format", formats[i], 2);
        compatible("compatible", parent, NULL, NULL, formats[i], 0);
    }
    for (i = 0; i < sizeof options / sizeof options[0]; i++) {
        line("compatible.options", options[i]);
        compatible("compatible", parent, NULL, NULL, NULL, options[i]);
    }
    SLOT(CALL5, parent, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(parent, 0, 0, 0, 0, (DWORD)&made);
    faces("compatible", made);
    more_state(made);
    owned("compatible", made);
    line("parent.refs", references(parent));
    release_line("parent.release", parent);
    release_line("compatible.left.release", made);
}

void entry(void) {
    void *target, *second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dtarget");
    creations();
    target = target_new();
    faces("target", target);
    owned("target", target);
    /* 同じウィンドウの二つ目の描画先。 */
    second = target_new();
    owned("second", second);
    release_line("second.release", second);
    release_line("target.release", target);
    changes();
    resizes();
    supported();
    compatibles();
    target_end("d2dtarget");
    ExitProcess(42);
}
