/*
 * Direct2D のビットマップのブラシの縦断シナリオ (作る値、読み書きする方法の答え、照会と参照の数、誤り)。
 */
#include "d2dtarget.h"

static void *target;
static DWORD pixels[16];

static void state(const char *name, void *brush, void *expected) {
    DWORD got[8];
    void *held = UNTOUCHED;
    put(name);
    put("\r\n");
    line("  across", SLOT(CALL0, brush, BBRUSH_GET_EXTEND_MODE_X)(brush));
    line("  down", SLOT(CALL0, brush, BBRUSH_GET_EXTEND_MODE_Y)(brush));
    line("  interpolation", SLOT(CALL0, brush, BBRUSH_GET_INTERPOLATION_MODE)(brush));
    number("  opacity", brush, BBRUSH_GET_OPACITY);
    fill(got, 8);
    SLOT(CALL1, brush, BBRUSH_GET_TRANSFORM)(brush, (DWORD)got);
    words("  transform", got, 7);
    SLOT(CALL1, brush, BBRUSH_GET_BITMAP)(brush, (DWORD)&held);
    line("  bitmap.same", held == expected);
    line("  bitmap.null", held == NULL);
    if (held != NULL && held != UNTOUCHED) {
        line("  bitmap.refs", SLOT(CALL0, held, D3D9_RELEASE)(held));
    }
}

static void *bitmap_new(void *from) {
    static const DWORD plain[4] = {BGRA, PREMULTIPLIED, 0, 0};
    void *made = NULL;
    SLOT(CALL6, from, TARGET_CREATE_BITMAP)(from, 4, 4, (DWORD)pixels, 16, (DWORD)plain, (DWORD)&made);
    return made;
}

static void *created(const char *name, void *bitmap, const DWORD *modes, const DWORD *properties) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL4, target, TARGET_CREATE_BITMAP_BRUSH)(target, (DWORD)bitmap, (DWORD)modes, (DWORD)properties, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

static void modes1(const char *name, void *brush) {
    put(name);
    line("  mode1", SLOT(CALL0, brush, BBRUSH_GET_INTERPOLATION_MODE1)(brush));
    line("  mode", SLOT(CALL0, brush, BBRUSH_GET_INTERPOLATION_MODE)(brush));
}

/* 装置の文脈の CreateBitmapBrush (1.1) と、補間の方式の二つの読み書き。 */
static void context_brushes(void *bitmap) {
    static const DWORD context_iid[4] = {0xe8f7fe7a, 0x466d191c, 0x569795ad, 0x98a9bd78};
    static const DWORD made[][3] = {{0, 0, 0}, {1, 2, 1}, {0, 0, 2}, {0, 0, 3}, {0, 0, 4}, {0, 0, 5},
                                    {0, 0, 6}, {0, 0, 0xFFFFFFFFu}, {3, 0, 0}, {0, 3, 0}};
    static const DWORD values[] = {0, 1, 2, 3, 4, 5, 6, 0xFFFFFFFFu};
    void *context = NULL, *brush;
    DWORD i;
    line("context", SLOT(CALL2, target, D3D9_QUERY_INTERFACE)(target, (DWORD)context_iid, (DWORD)&context));
    brush = UNTOUCHED;
    made_line("context.null", SLOT(CALL4, context, CONTEXT_CREATE_BITMAP_BRUSH)(context, (DWORD)bitmap, 0, 0, (DWORD)&brush), &brush);
    state("context.null.get", brush, bitmap);
    modes1("context.null.modes", brush);
    faces("context.null", brush);
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        SLOT(CALL1, brush, BBRUSH_SET_INTERPOLATION_MODE1)(brush, values[i]);
        line("set1", values[i]);
        modes1("set1.get", brush);
    }
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        SLOT(CALL1, brush, BBRUSH_SET_INTERPOLATION_MODE1)(brush, 5);
        SLOT(CALL1, brush, BBRUSH_SET_INTERPOLATION_MODE)(brush, values[i]);
        line("set", values[i]);
        modes1("set.get", brush);
    }
    release_line("context.null.release", brush);
    for (i = 0; i < sizeof made / sizeof made[0]; i++) {
        words("context.modes", made[i], 3);
        brush = UNTOUCHED;
        {
            DWORD hr = SLOT(CALL4, context, CONTEXT_CREATE_BITMAP_BRUSH)(context, (DWORD)bitmap, (DWORD)made[i], 0, (DWORD)&brush);
            made_line("context.made", hr, &brush);
            if (hr == 0) {
                state("context.get", brush, bitmap);
                modes1("context.made.modes", brush);
                release_line("context.release", brush);
            }
        }
    }
    release_line("context.context.release", context);
}

void entry(void) {
    static const DWORD modes[][3] = {{0, 0, 0}, {1, 2, 1}, {2, 1, 0}, {3, 0, 0}, {0, 3, 0}, {0, 0, 2}, {0xFFFFFFFFu, 0, 1}};
    static const DWORD properties[7] = {HALF, TWO, ONE, ZERO, FOUR, TEN, ONE};
    static const DWORD values[][2] = {{1, TEN}, {2, ZERO}, {3, NAN}, {0xFFFFFFFFu, MINUS}, {0, ONE}};
    void *bitmap, *second, *other, *foreign, *brush;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dbbrush");
    target = target_new();
    bitmap = bitmap_new(target);
    second = bitmap_new(target);
    line("bbrush.bitmap.before", references(bitmap));
    brush = created("bbrush.plain", bitmap, NULL, NULL);
    if (brush != NULL) {
        line("bbrush.bitmap.held", references(bitmap));
        state("bbrush.get", brush, bitmap);
        faces("bbrush", brush);
        {
            static const DWORD iid[4] = {0x41343a53, 0x49a2e41a, 0x7921cd91, 0xe562bb3b};
            face("bbrush", brush, "bitmapbrush1", iid);
        }
        owned("bbrush", brush);
        for (i = 0; i < sizeof values / sizeof values[0]; i++) {
            SLOT(CALL1, brush, BBRUSH_SET_EXTEND_MODE_X)(brush, values[i][0]);
            SLOT(CALL1, brush, BBRUSH_SET_EXTEND_MODE_Y)(brush, values[i][0]);
            SLOT(CALL1, brush, BBRUSH_SET_INTERPOLATION_MODE)(brush, values[i][0]);
            SLOT(CALL1, brush, BBRUSH_SET_OPACITY)(brush, values[i][1]);
            state("bbrush.set", brush, bitmap);
        }
        SLOT(CALL1, brush, BBRUSH_SET_BITMAP)(brush, (DWORD)second);
        line("bbrush.swap.first", references(bitmap));
        line("bbrush.swap.second", references(second));
        state("bbrush.swapped", brush, second);
        SLOT(CALL1, brush, BBRUSH_SET_BITMAP)(brush, 0);
        line("bbrush.unset.second", references(second));
        state("bbrush.unset", brush, NULL);
        SLOT(CALL1, brush, BBRUSH_SET_BITMAP)(brush, (DWORD)bitmap);
        /* 範囲の外の番号を渡した後も塗れる。 */
        for (i = 0; i < 2; i++) {
            static const DWORD place[4] = {ZERO, ZERO, TEN, TEN};
            SLOT(CALL1, brush, BBRUSH_SET_EXTEND_MODE_X)(brush, i == 0 ? 3 : 0);
            SLOT(CALL1, brush, BBRUSH_SET_EXTEND_MODE_Y)(brush, 0);
            SLOT(CALL1, brush, BBRUSH_SET_INTERPOLATION_MODE)(brush, i == 0 ? 0 : 2);
            begin(target);
            SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)brush);
            line("bbrush.invalid.end", end(target));
        }
        release_line("bbrush.release", brush);
        line("bbrush.bitmap.left", references(bitmap));
    }
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++) {
        words("modes", modes[i], 3);
        brush = created("bbrush.modes", bitmap, modes[i], i == 1 ? properties : NULL);
        if (brush != NULL) {
            state("bbrush.get", brush, bitmap);
            release_line("bbrush.release", brush);
        }
    }
    other = target_new();
    foreign = bitmap_new(other);
    brush = created("bbrush.foreign", foreign, NULL, NULL);
    if (brush != NULL) {
        static const DWORD place[4] = {ZERO, ZERO, TEN, TEN};
        begin(target);
        SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)brush);
        line("bbrush.foreign.end", end(target));
        release_line("bbrush.foreign.release", brush);
    }
    brush = created("bbrush.none", NULL, NULL, NULL);
    if (brush != NULL) {
        static const DWORD place[4] = {ZERO, ZERO, TEN, TEN};
        state("bbrush.none.get", brush, NULL);
        begin(target);
        SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)brush);
        line("bbrush.none.end", end(target));
        release_line("bbrush.none.release", brush);
    }
    release_line("bbrush.foreign.bitmap", foreign);
    release_line("bbrush.other", other);
    context_brushes(bitmap);
    release_line("bbrush.second", second);
    release_line("bbrush.first", bitmap);
    release_line("target.release", target);
    target_end("d2dbbrush");
    ExitProcess(42);
}
