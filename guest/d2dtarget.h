/* Direct2D の描画先のゲストが使う、ウィンドウと描画先の作り方と値の書き方。 */
#ifndef SAKE_GUEST_D2DTARGET_H
#define SAKE_GUEST_D2DTARGET_H

#include "out.h"
#include "d2d.h"
#include "input.h"

int _fltused = 0;

#define UNTOUCHED ((void *)0xCCCCCCCCu)
#define FILL 0xCCCCCCCCu
#define ZERO 0u
#define HALF 0x3F000000u
#define ONE 0x3F800000u
#define TWO 0x40000000u
#define FOUR 0x40800000u
#define TEN 0x41200000u
#define DOTS96 0x42C00000u
#define DOTS120 0x42F00000u
#define DOTS144 0x43100000u
#define NAN 0x7FC01234u
#define ENDLESS 0x7F800000u
#define MINUS 0xC0400000u
#define HUGE 0x7E967699u
#define BGRA 87u
#define PREMULTIPLIED 1u

typedef float(WINAPI *GETFLOAT)(void *self);

static void *factory;
static HWND window;

static DWORD kind_of(const void *made) {
    return made == NULL ? 0u : (made == UNTOUCHED ? 2u : 1u);
}

/* 参照の数を、増やして減らして読む。 */
static inline DWORD references(void *object) {
    SLOT(CALL0, object, D3D9_ADD_REF)(object);
    return SLOT(CALL0, object, D3D9_RELEASE)(object);
}

static inline void words(const char *name, const DWORD *values, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(values[i]);
    }
    put("\r\n");
}

static inline void fill(DWORD *values, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        values[i] = FILL;
    }
}

static inline void made_line(const char *name, DWORD hr, void *const *made) {
    put(name);
    put("=");
    put_hex(hr);
    put(" out=");
    put_hex(kind_of(*made));
    put("\r\n");
}

/* 方法 `slot` が構造体で返す `count` 個の語。一つ多く読み、書き過ぎないことも見る。 */
static inline void structure(const char *name, void *object, DWORD slot, DWORD count) {
    DWORD got[8];
    fill(got, 8);
    SLOT(CALL1, object, slot)(object, (DWORD)got);
    words(name, got, count + 1);
}

/* 方法 `slot` が浮動小数点で返す値のビット。 */
static inline void number(const char *name, void *object, DWORD slot) {
    union {
        float value;
        DWORD bits;
    } got;
    got.value = SLOT(GETFLOAT, object, slot)(object);
    line(name, got.bits);
}

static inline void face(const char *name, void *object, const char *wanted, const DWORD *iid) {
    void *got = UNTOUCHED;
    DWORD hr = SLOT(CALL2, object, D3D9_QUERY_INTERFACE)(object, (DWORD)iid, (DWORD)&got);
    put(name);
    put(".");
    put(wanted);
    put("=");
    put_hex(hr);
    put(" out=");
    put_hex(kind_of(got));
    put(" same=");
    put_hex((DWORD)(got == object));
    if (hr == 0) {
        put(" refs=");
        put_hex(SLOT(CALL0, got, D3D9_RELEASE)(got));
    }
    put("\r\n");
}

static inline void faces(const char *name, void *object) {
    DWORD i;
    for (i = 0; i < D2D_FACES; i++) {
        face(name, object, d2d_faces[i].name, d2d_faces[i].iid);
    }
    for (i = 0; i < D2D_TARGET_FACES; i++) {
        face(name, object, d2d_target_faces[i].name, d2d_target_faces[i].iid);
    }
}

/* 物 `object` の工場と、工場と物の参照の数。 */
static inline void owned(const char *name, void *object) {
    void *got = UNTOUCHED;
    SLOT(CALL1, object, GEOMETRY_GET_FACTORY)(object, (DWORD)&got);
    put(name);
    put(".factory same=");
    put_hex((DWORD)(got == factory));
    put(" factory.refs=");
    put_hex(SLOT(CALL0, got, FACTORY_RELEASE)(got));
    put(" refs=");
    put_hex(references(object));
    put("\r\n");
}

static inline void release_line(const char *name, void *object) {
    line(name, SLOT(CALL0, object, D3D9_RELEASE)(object));
}

/* ウィンドウの描画先を作る。properties は D2D1_RENDER_TARGET_PROPERTIES、place は D2D1_HWND_RENDER_TARGET_PROPERTIES。 */
static inline DWORD target_with(const DWORD *properties, const DWORD *place, void **made) {
    *made = UNTOUCHED;
    return SLOT(CALL3, factory, FACTORY_CREATE_HWND_RENDER_TARGET)(factory, (DWORD)properties, (DWORD)place, (DWORD)made);
}

/* 64 x 48 画素の描画先。 */
static inline void *target_new(void) {
    static const DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    DWORD place[4];
    void *made;
    place[0] = (DWORD)window;
    place[1] = 64;
    place[2] = 48;
    place[3] = 0;
    if (target_with(properties, place, &made) != 0) {
        put("target: failed\r\n");
        ExitProcess(1);
    }
    return made;
}

static inline void begin(void *target) {
    SLOT(CALL0, target, TARGET_BEGIN_DRAW)(target);
}

static inline DWORD end(void *target) {
    return SLOT(CALL2, target, TARGET_END_DRAW)(target, 0, 0);
}

static LRESULT CALLBACK target_window(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

/* 位置 (x, y) に、大きさ width x height で様式 style のウィンドウを作って見せ、工場を作る。 */
static inline void target_start_styled(const char *name, DWORD style, int x, int y, int width, int height) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    put(name);
    put(": start\r\n");
    wc.style = 0;
    wc.proc = target_window;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeD2dTarget";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeD2dTarget", "d2dtarget", style, x, y, width, height, NULL, NULL, instance, NULL);
    ShowWindow(window, SW_SHOW);
    line("window", window != NULL);
    line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory));
}

/* 位置 (x, y) に、クライアントが width x height 画素の枠の無いウィンドウを作って見せ、工場を作る。 */
static inline void target_start_at(const char *name, int x, int y, int width, int height) {
    target_start_styled(name, WS_POPUP, x, y, width, height);
}

/* 200 x 100 画素のクライアントを持つ枠の無いウィンドウと、工場を作る。 */
static inline void target_start(const char *name) {
    target_start_at(name, 20, 30, 200, 100);
}

static inline void target_end(const char *name) {
    release_line("factory.release", factory);
    put(name);
    put(": end\r\n");
}

#endif
