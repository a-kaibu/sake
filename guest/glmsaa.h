/* 複数の標本のレンダーバッファーを使うゲストの共通の部分: 関数を引き、標本の数を選んで的を作り、画素を書き出す。 */
#ifndef SAKE_GUEST_GLMSAA_H
#define SAKE_GUEST_GLMSAA_H

#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define SIDE 16

#define CALLS(f)                                                                                          \
    f(gen_frames, "glGenFramebuffers", void, (int count, DWORD *names))                                  \
    f(bind_frame, "glBindFramebuffer", void, (DWORD target, DWORD name))                                 \
    f(gen_buffers, "glGenRenderbuffers", void, (int count, DWORD *names))                                \
    f(bind_buffer, "glBindRenderbuffer", void, (DWORD target, DWORD name))                               \
    f(store, "glRenderbufferStorage", void, (DWORD target, DWORD format, int width, int height))         \
    f(store_many, "glRenderbufferStorageMultisample", void, (DWORD target, int samples, DWORD format, int width, int height)) \
    f(attach_buffer, "glFramebufferRenderbuffer", void, (DWORD target, DWORD point, DWORD kind, DWORD name)) \
    f(checked, "glCheckFramebufferStatus", DWORD, (DWORD target))                                        \
    f(buffer_of, "glGetRenderbufferParameteriv", void, (DWORD target, DWORD which, int *held))           \
    f(blit, "glBlitFramebuffer", void, (int x0, int y0, int x1, int y1, int u0, int v0, int u1, int v1, DWORD mask, DWORD filter))

CALLS(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                 \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name); \
    line(name, pointer != NULL);

static void buffer_asked(const char *name, DWORD which) {
    static int held[4];
    held[0] = -1;
    buffer_of(0x8D41, which, held);
    value(name, (DWORD)held[0]);
}

static inline void seen_pixels(void) {
    static DWORD seen[SIDE * SIDE];
    int i;
    for (i = 0; i < SIDE * SIDE; i++) {
        seen[i] = 0x11223344u;
    }
    glReadPixels(0, 0, SIDE, SIDE, GL_RGBA, GL_UNSIGNED_BYTE, seen);
    dump("row", (const BYTE *)seen, SIDE * 4, SIDE);
}

static DWORD color_of[3], depth_of[3], frame_of[3];

/* 番号 `which` のフレームバッファーに、標本 `samples` の色と奥行きを付ける。 */
static inline void target(int which, int samples) {
    bind_frame(0x8D40, frame_of[which]);
    bind_buffer(0x8D41, color_of[which]);
    store_many(0x8D41, samples, 0x8058, SIDE, SIDE);
    line("color error", glGetError());
    buffer_asked("samples", 0x8CAB);
    attach_buffer(0x8D40, 0x8CE0, 0x8D41, color_of[which]);
    bind_buffer(0x8D41, depth_of[which]);
    store_many(0x8D41, samples, 0x81A6, SIDE, SIDE);
    attach_buffer(0x8D40, 0x8D00, 0x8D41, depth_of[which]);
    line("status", checked(0x8D40));
}

static void corner(float x, float y, float z) {
    glVertex3f(x / 8.0f - 1.0f, y / 8.0f - 1.0f, z);
}

/* ドライバーの文脈を付けて関数を引き、三つの的の名前を作る。 */
static void msaa_start(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class("gl2", 0x20u);
    window = gl_window("gl2");
    dc = GetDC(window);
    for (i = 0; i < (int)sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER;
    want.color_bits = 32;
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glViewport(0, 0, SIDE, SIDE);
    CALLS(FIND_ONE)
    gen_frames(3, frame_of);
    gen_buffers(3, color_of);
    gen_buffers(3, depth_of);
}

static void msaa_end(const char *last) {
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put(last);
}

#endif
