/*
 * Direct2D のブラシ (単色と線形グラデーション) と色の並び (ID2D1GradientStopCollection) の縦断シナリオ。
 *
 * 作るときの値と読む方法の答え、照会、参照の数、値を変える方法の答えを書く。
 */
#include "d2dtarget.h"

static void *target;

static void brush_state(const char *name, void *brush) {
    DWORD got[8];
    put(name);
    put("\r\n");
    number("  opacity", brush, SOLID_GET_OPACITY);
    fill(got, 8);
    SLOT(CALL1, brush, SOLID_GET_TRANSFORM)(brush, (DWORD)got);
    words("  transform", got, 7);
}

static void brush_changes(void *brush) {
    static const DWORD opacities[] = {ZERO, HALF, ONE, TWO, MINUS, NAN, ENDLESS};
    static const DWORD matrices[][6] = {{TWO, ONE, ZERO, FOUR, TEN, ONE}, {ZERO, ZERO, ZERO, ZERO, ZERO, ZERO}, {NAN, ONE, ENDLESS, ONE, MINUS, HUGE}};
    DWORD i;
    for (i = 0; i < sizeof opacities / sizeof opacities[0]; i++) {
        SLOT(CALL1, brush, SOLID_SET_OPACITY)(brush, opacities[i]);
        number("opacity", brush, SOLID_GET_OPACITY);
    }
    for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
        SLOT(CALL1, brush, SOLID_SET_TRANSFORM)(brush, (DWORD)matrices[i]);
        brush_state("brush.changed", brush);
    }
}

static void solids(void) {
    static const DWORD colors[][4] = {{ONE, HALF, ZERO, ONE}, {TWO, MINUS, HUGE, HALF}, {NAN, ENDLESS, 0xFF800000u, NAN}, {ZERO, ZERO, ZERO, ZERO}};
    static const DWORD properties[][7] = {
        {HALF, TWO, ONE, ZERO, FOUR, TEN, ONE}, {MINUS, ZERO, ZERO, ZERO, ZERO, ZERO, ZERO}, {TWO, NAN, ONE, ONE, ENDLESS, ONE, ONE}, {NAN, ONE, ZERO, ZERO, ONE, ZERO, ZERO},
    };
    DWORD i, hr;
    void *made;
    for (i = 0; i < 4; i++) {
        made = UNTOUCHED;
        hr = SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)colors[i], 0, (DWORD)&made);
        made_line("solid", hr, &made);
        if (hr != 0) {
            continue;
        }
        structure("solid.color", made, SOLID_GET_COLOR, 4);
        brush_state("solid.get", made);
        SLOT(CALL1, made, SOLID_SET_COLOR)(made, (DWORD)colors[(i + 1) % 4]);
        structure("solid.set", made, SOLID_GET_COLOR, 4);
        if (i == 0) {
            faces("solid", made);
            owned("solid", made);
            line("solid.target.refs", references(target));
            brush_changes(made);
        }
        release_line("solid.release", made);
    }
    for (i = 0; i < 4; i++) {
        made = UNTOUCHED;
        hr = SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)colors[0], (DWORD)properties[i], (DWORD)&made);
        made_line("solid.properties", hr, &made);
        if (hr == 0) {
            brush_state("solid.properties.get", made);
            release_line("solid.release", made);
        }
    }
}

static const DWORD stops[][5] = {
    {ZERO, ONE, ZERO, ZERO, ONE}, {HALF, ZERO, TWO, MINUS, HALF}, {ONE, ZERO, ZERO, ONE, ZERO}, {TWO, NAN, ENDLESS, ZERO, ONE}, {MINUS, ONE, ONE, ONE, ONE}, {NAN, ONE, ONE, ONE, ONE},
};

static void *stops_new(const char *name, DWORD from, DWORD count, DWORD gamma, DWORD mode) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops[from], count, gamma, mode, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

static void collections(void) {
    static const DWORD kinds[][2] = {{0, 0}, {1, 1}, {0, 2}, {0, 3}, {2, 0}, {0xFFFFFFFFu, 0}, {0, 0xFFFFFFFFu}};
    DWORD got[32], from, count, i, k;
    void *made;
    for (from = 0; from < 6; from++) {
        for (count = 0; count + from <= 6; count++) {
            put("stops ");
            put_hex(from);
            put(" ");
            put_hex(count);
            made = stops_new("", from, count, 0, 0);
            if (made == NULL) {
                continue;
            }
            line("stops.count", SLOT(CALL0, made, STOPS_GET_GRADIENT_STOP_COUNT)(made));
            fill(got, 32);
            SLOT(CALL2, made, STOPS_GET_GRADIENT_STOPS)(made, (DWORD)got, count);
            for (k = 0; k <= count && k < 6; k++) {
                words("stops.get", got + 5 * k, 5);
            }
            release_line("stops.release", made);
        }
    }
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        words("stops.kind", kinds[i], 2);
        made = stops_new("stops.made", 0, 2, kinds[i][0], kinds[i][1]);
        if (made != NULL) {
            line("stops.gamma", SLOT(CALL0, made, STOPS_GET_COLOR_INTERPOLATION_GAMMA)(made));
            line("stops.mode", SLOT(CALL0, made, STOPS_GET_EXTEND_MODE)(made));
            release_line("stops.release", made);
        }
    }
    made = stops_new("stops.short", 0, 3, 0, 0);
    /* 持つ数より少ない数と多い数で読む。 */
    for (i = 0; i < 6; i++) {
        fill(got, 32);
        SLOT(CALL2, made, STOPS_GET_GRADIENT_STOPS)(made, (DWORD)got, i);
        line("stops.read", i);
        for (k = 0; k < 6; k++) {
            words("stops.read.get", got + 5 * k, 5);
        }
    }
    faces("stops", made);
    owned("stops", made);
    release_line("stops.release", made);
}

static void linears(void) {
    static const DWORD lines[][4] = {{ZERO, ONE, TEN, TWO}, {ONE, ONE, ONE, ONE}, {NAN, ENDLESS, MINUS, HUGE}};
    static const DWORD properties[7] = {HALF, TWO, ONE, ZERO, FOUR, TEN, ONE};
    void *collection = stops_new("linear.stops", 0, 3, 0, 1);
    void *made, *got;
    DWORD i, hr;
    for (i = 0; i < 3; i++) {
        made = UNTOUCHED;
        hr = SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)lines[i], i == 1 ? (DWORD)properties : 0, (DWORD)collection, (DWORD)&made);
        made_line("linear", hr, &made);
        if (hr != 0) {
            continue;
        }
        structure("linear.start", made, LINEAR_GET_START_POINT, 2);
        structure("linear.end", made, LINEAR_GET_END_POINT, 2);
        brush_state("linear.get", made);
        SLOT(CALL2, made, LINEAR_SET_START_POINT)(made, lines[(i + 2) % 3][0], lines[(i + 2) % 3][1]);
        SLOT(CALL2, made, LINEAR_SET_END_POINT)(made, lines[(i + 2) % 3][2], lines[(i + 2) % 3][3]);
        structure("linear.start.set", made, LINEAR_GET_START_POINT, 2);
        structure("linear.end.set", made, LINEAR_GET_END_POINT, 2);
        got = UNTOUCHED;
        SLOT(CALL1, made, LINEAR_GET_GRADIENT_STOP_COLLECTION)(made, (DWORD)&got);
        line("linear.stops.same", got == collection);
        line("linear.stops.refs", SLOT(CALL0, got, STOPS_RELEASE)(got));
        if (i == 0) {
            faces("linear", made);
            owned("linear", made);
            brush_changes(made);
        }
        release_line("linear.release", made);
    }
    line("linear.stops.left", references(collection));
    release_line("linear.stops.release", collection);
}

/* 描画先を先に放しても、作った物は残るか。別の描画先の物を使えるか。 */
static void lives(void) {
    static const DWORD color[4] = {ONE, HALF, ZERO, ONE};
    static const DWORD place[4] = {ONE, ONE, TEN, TEN};
    void *second = target_new();
    void *near = UNTOUCHED, *far = UNTOUCHED, *child = UNTOUCHED;
    SLOT(CALL3, second, TARGET_CREATE_SOLID_COLOR_BRUSH)(second, (DWORD)color, 0, (DWORD)&far);
    SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)color, 0, (DWORD)&near);
    SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 0, (DWORD)&child);
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)near);
    line("draw.near", end(target));
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)far);
    line("draw.far", end(target));
    begin(child);
    SLOT(CALL2, child, TARGET_FILL_RECTANGLE)(child, (DWORD)place, (DWORD)near);
    line("draw.child", end(child));
    release_line("second.release", second);
    structure("far.color", far, SOLID_GET_COLOR, 4);
    owned("far", far);
    release_line("far.release", far);
    release_line("near.release", near);
    release_line("child.release", child);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dbrush");
    target = target_new();
    solids();
    collections();
    linears();
    lives();
    release_line("target.release", target);
    target_end("d2dbrush");
    ExitProcess(42);
}
