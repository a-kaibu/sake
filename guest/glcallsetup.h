/* wglGetProcAddress で引いた関数を名前の通りの変数で呼ぶゲストの共通の部分。番地の有無と、呼んだ後の状態の語を書き出す。 */
#ifndef SAKE_GUEST_GLCALLSETUP_H
#define SAKE_GUEST_GLCALLSETUP_H

#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

static void *load(const char *name) {
    void *at = wglGetProcAddress(name);
    line(name, at != NULL);
    return at;
}

static void words(const char *name, const DWORD *held, int count) {
    int i;
    put(name);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(held[i]);
    }
    put("\r\n");
    line("error", glGetError());
}

static inline void floats(const char *name, const float *held, int count) {
    words(name, (const DWORD *)held, count);
}

static inline void ints(const char *name, const int *held, int count) {
    words(name, (const DWORD *)held, count);
}

static void shown(const char *name);

/* `name` の番地があれば、続く文で呼び、状態を書き出す。 */
#define WITH(type, name) for (type name = (type)load(#name); name != NULL; shown(#name), name = NULL)

/* 互換パックの文脈を持つ窓。 */
static void open_gl(const char *name) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD i;
    int index;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class(name, 0x20u);
    window = gl_window(name);
    dc = GetDC(window);
    for (i = 0; i < sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER;
    want.color_bits = 32;
    want.depth_bits = 24;
    index = ChoosePixelFormat(dc, &want);
    line("format", SetPixelFormat(dc, index, &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
}

#endif
