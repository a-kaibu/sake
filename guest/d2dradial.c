/*
 * Direct2D の円形グラデーションのブラシの縦断シナリオ (作る値、読み書きする方法の答え、照会と参照の数)。
 */
#include "d2dtarget.h"

static void *target;

static const DWORD stops[][5] = {{ZERO, ONE, ZERO, ZERO, ONE}, {HALF, ZERO, TWO, MINUS, HALF}, {ONE, ZERO, ZERO, ONE, ZERO}};

static void state(const char *name, void *brush) {
    DWORD got[8];
    put(name);
    put("\r\n");
    structure("  center", brush, RADIAL_GET_CENTER, 2);
    structure("  offset", brush, RADIAL_GET_GRADIENT_ORIGIN_OFFSET, 2);
    number("  across", brush, RADIAL_GET_RADIUS_X);
    number("  down", brush, RADIAL_GET_RADIUS_Y);
    number("  opacity", brush, RADIAL_GET_OPACITY);
    fill(got, 8);
    SLOT(CALL1, brush, RADIAL_GET_TRANSFORM)(brush, (DWORD)got);
    words("  transform", got, 7);
}

static void changes(void *brush) {
    static const DWORD values[][2] = {{TEN, TWO}, {ZERO, ZERO}, {NAN, ENDLESS}, {MINUS, HUGE}};
    DWORD i;
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        SLOT(CALL2, brush, RADIAL_SET_CENTER)(brush, values[i][0], values[i][1]);
        SLOT(CALL2, brush, RADIAL_SET_GRADIENT_ORIGIN_OFFSET)(brush, values[i][1], values[i][0]);
        SLOT(CALL1, brush, RADIAL_SET_RADIUS_X)(brush, values[i][0]);
        SLOT(CALL1, brush, RADIAL_SET_RADIUS_Y)(brush, values[i][1]);
        SLOT(CALL1, brush, RADIAL_SET_OPACITY)(brush, values[i][0]);
        state("radial.set", brush);
    }
}

void entry(void) {
    static const DWORD places[][6] = {{TEN, TWO, ZERO, ONE, FOUR, TEN}, {NAN, ENDLESS, MINUS, HUGE, ZERO, MINUS}};
    static const DWORD properties[7] = {HALF, TWO, ONE, ZERO, FOUR, TEN, ONE};
    void *collection = UNTOUCHED, *other = UNTOUCHED, *made, *got;
    DWORD i, hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dradial");
    target = target_new();
    SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, 3, 0, 1, (DWORD)&collection);
    line("radial.stops.before", references(collection));
    for (i = 0; i < 2; i++) {
        made = UNTOUCHED;
        hr = SLOT(CALL4, target, TARGET_CREATE_RADIAL_GRADIENT_BRUSH)(target, (DWORD)places[i], i == 1 ? (DWORD)properties : 0, (DWORD)collection, (DWORD)&made);
        made_line("radial", hr, &made);
        if (hr != 0) {
            continue;
        }
        line("radial.stops.held", references(collection));
        state("radial.get", made);
        got = UNTOUCHED;
        SLOT(CALL1, made, RADIAL_GET_GRADIENT_STOP_COLLECTION)(made, (DWORD)&got);
        line("radial.stops.same", got == collection);
        line("radial.stops.refs", SLOT(CALL0, got, STOPS_RELEASE)(got));
        if (i == 0) {
            faces("radial", made);
            owned("radial", made);
            changes(made);
        }
        release_line("radial.release", made);
        line("radial.stops.left", references(collection));
    }
    other = UNTOUCHED;
    hr = SLOT(CALL4, target, TARGET_CREATE_RADIAL_GRADIENT_BRUSH)(target, (DWORD)places[0], 0, 0, (DWORD)&other);
    made_line("radial.nocollection", hr, &other);
    release_line("radial.stops.release", collection);
    release_line("target.release", target);
    target_end("d2dradial");
    ExitProcess(42);
}
