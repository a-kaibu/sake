/*
 * Direct2D の装置の文脈の CreateGradientStopCollection (1.1) と ID2D1GradientStopCollection1 の答えと、その並びで塗る画素。
 */
#include "d2dpaint.h"

static const DWORD context_iid[4] = {0xe8f7fe7a, 0x466d191c, 0x569795ad, 0x98a9bd78};
static const DWORD stops1_iid[4] = {0xae1572f4, 0x47775dd0, 0x79928b99, 0x3be62a47};
static const float two[][5] = {{0.0f, 1.0f, 0.2f, 0.0f, 1.0f}, {1.0f, 0.0f, 0.4f, 1.0f, 0.25f}};
static void *context;

/* ID2D1GradientStopCollection1 の、1.0 の 8 個の後の方法。 */
enum {
    STOPS1_GET_GRADIENT_STOPS1 = 8,
    STOPS1_GET_PRE_INTERPOLATION_SPACE,
    STOPS1_GET_POST_INTERPOLATION_SPACE,
    STOPS1_GET_BUFFER_PRECISION,
    STOPS1_GET_COLOR_INTERPOLATION_MODE,
};

static void getters(const char *name, void *collection) {
    void *newer = UNTOUCHED;
    DWORD got[11], i;
    DWORD hr = SLOT(CALL2, collection, D3D9_QUERY_INTERFACE)(collection, (DWORD)stops1_iid, (DWORD)&newer);
    put(name);
    line(".query", hr);
    line("  same", newer == collection);
    line("  count", SLOT(CALL0, collection, STOPS_GET_GRADIENT_STOP_COUNT)(collection));
    line("  gamma", SLOT(CALL0, collection, STOPS_GET_COLOR_INTERPOLATION_GAMMA)(collection));
    line("  extend", SLOT(CALL0, collection, STOPS_GET_EXTEND_MODE)(collection));
    for (i = 0; i < 2; i++) {
        fill(got, 11);
        SLOT(CALL2, collection, i == 0 ? STOPS_GET_GRADIENT_STOPS : STOPS1_GET_GRADIENT_STOPS1)(collection, (DWORD)got, 2);
        words(i == 0 ? "  stops" : "  stops1", got, 11);
    }
    if (hr != 0) {
        return;
    }
    line("  pre", SLOT(CALL0, newer, STOPS1_GET_PRE_INTERPOLATION_SPACE)(newer));
    line("  post", SLOT(CALL0, newer, STOPS1_GET_POST_INTERPOLATION_SPACE)(newer));
    line("  precision", SLOT(CALL0, newer, STOPS1_GET_BUFFER_PRECISION)(newer));
    line("  mode", SLOT(CALL0, newer, STOPS1_GET_COLOR_INTERPOLATION_MODE)(newer));
    line("  newer.release", SLOT(CALL0, newer, D3D9_RELEASE)(newer));
}

/* 並びの線形グラデーションで矩形を塗った画素。 */
static void paint(void *collection) {
    static const float from_to[4] = {1.0f, 0.0f, 23.0f, 0.0f};
    void *brush = NULL;
    line("linear", SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)from_to, 0, (DWORD)collection, (DWORD)&brush));
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
    show("filled", end(target));
    release(brush);
}

/* pre、post、精度、外の塗り方、混ぜ方の組で作る。 */
static void *made1(const DWORD *asked, DWORD count) {
    void *made = UNTOUCHED;
    DWORD hr;
    words("made", asked, 5);
    hr = SLOT(CALL8, context, CONTEXT_CREATE_GRADIENT_STOP_COLLECTION)(context, (DWORD)two, count, asked[0], asked[1], asked[2], asked[3], asked[4], (DWORD)&made);
    made_line("  made", hr, &made);
    return hr == 0 ? made : NULL;
}

void entry(void) {
    static const DWORD wrong[][5] = {{0, 1, 1, 0, 0}, {3, 1, 1, 0, 0}, {1, 0, 1, 0, 0}, {1, 3, 1, 0, 0},
                                     {1, 1, 6, 0, 0}, {1, 1, 1, 3, 0}, {1, 1, 1, 0, 2}};
    static const DWORD plain[5] = {1, 1, 1, 0, 0};
    DWORD asked[5], i, gamma, pre, post, precision, mode;
    void *collection;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dstops1");
    line("context", SLOT(CALL2, target, D3D9_QUERY_INTERFACE)(target, (DWORD)context_iid, (DWORD)&context));
    for (gamma = 0; gamma < 2; gamma++) {
        line("legacy", gamma);
        line("stops", SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)two, 2, gamma, gamma, (DWORD)&collection));
        getters("legacy", collection);
        paint(collection);
        release_line("legacy.release", collection);
    }
    for (i = 0; i < sizeof wrong / sizeof wrong[0]; i++) {
        collection = made1(wrong[i], 2);
        if (collection != NULL) {
            getters("wrong", collection);
            release_line("wrong.release", collection);
        }
    }
    line("none", made1(plain, 0) == NULL);
    for (precision = 0; precision < 6; precision++) {
        for (i = 0; i < 4; i++) {
            asked[0] = 1 + i / 2;
            asked[1] = 1 + i % 2;
            asked[2] = precision;
            asked[3] = precision % 3;
            asked[4] = 0;
            collection = made1(asked, 2);
            if (collection != NULL) {
                getters("sized", collection);
                release_line("sized.release", collection);
            }
        }
    }
    for (pre = 1; pre < 3; pre++) {
        for (post = 1; post < 3; post++) {
            for (mode = 0; mode < 2; mode++) {
                asked[0] = pre;
                asked[1] = post;
                asked[2] = 1;
                asked[3] = 0;
                asked[4] = mode;
                collection = made1(asked, 2);
                if (collection != NULL) {
                    getters("drawn", collection);
                    faces("drawn", collection);
                    paint(collection);
                    release_line("drawn.release", collection);
                }
            }
        }
    }
    release_line("context.release", context);
    release(target);
    target_end("d2dstops1");
    ExitProcess(42);
}
