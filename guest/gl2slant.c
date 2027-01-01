/*
 * 傾いた太さ 1 の線が、どの画素を点けるかを確かめる。端が画素の菱形の辺の上にある線と、菱形の頂点をちょうど通る線は描かない。
 * Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define SIDE 48

static void drawn(float x0, float y0, float x1, float y1) {
    static DWORD seen[SIDE * SIDE];
    DWORD count = 0;
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glVertex2f(x0 / 32.0f - 1.0f, y0 / 32.0f - 1.0f);
    glVertex2f(x1 / 32.0f - 1.0f, y1 / 32.0f - 1.0f);
    glEnd();
    glReadPixels(0, 0, SIDE, SIDE, GL_RGBA, GL_UNSIGNED_BYTE, seen);
    for (i = 0; i < SIDE * SIDE; i++) {
        if (seen[i] & 0x00FFFFFFu) {
            line("lit", (DWORD)((i % SIDE) * 100 + i / SIDE));
            count++;
        }
    }
    line("count", count);
}

static DWORD state = 1;

static int below(DWORD bound) {
    state = state * 1664525u + 1013904223u;
    return (int)((state >> 16) % bound);
}

/* 1/256 画素の格子の線を、始点と長さを乱数で決めて `count` 本描く。菱形の辺や頂点に重なる 3 本は飛ばす。 */
static void all(int count) {
    int at;
    state = 1;
    for (at = 0; at < count; at++) {
        int x0 = 3072 + below(6144);
        int y0 = 3072 + below(6144);
        int x1 = x0 + below(4096) - 2048;
        int y1 = y0 + below(4096) - 2048;
        if (at == 84 || at == 156 || at == 255) {
            continue;
        }
        line("case", (DWORD)at);
        drawn((float)x0 / 256.0f, (float)y0 / 256.0f, (float)x1 / 256.0f, (float)y1 / 256.0f);
    }
}

IMPORT void *WINAPI wglGetProcAddress(const char *name);

/* 画面の上下を返さないフレームバッファーでも同じ線を描く。 */
static void offscreen(void) {
    void(WINAPI * generate)(int count, DWORD *names) = (void(WINAPI *)(int, DWORD *))wglGetProcAddress("glGenFramebuffers");
    void(WINAPI * bind)(DWORD target, DWORD name) = (void(WINAPI *)(DWORD, DWORD))wglGetProcAddress("glBindFramebuffer");
    void(WINAPI * attach)(DWORD target, DWORD point, DWORD kind, DWORD name, int level) =
        (void(WINAPI *)(DWORD, DWORD, DWORD, DWORD, int))wglGetProcAddress("glFramebufferTexture2D");
    DWORD frame = 0, texture = 0;
    generate(1, &frame);
    bind(0x8D40, frame);
    glGenTextures(1, &texture);
    glBindTexture(0x0DE1, texture);
    glTexImage2D(0x0DE1, 0, 0x1908, 64, 64, 0, 0x1908, 0x1401, NULL);
    attach(0x8D40, 0x8CE0, 0x0DE1, texture, 0);
    line("offscreen", glGetError());
    all(64);
    bind(0x8D40, 0);
}

void entry(void) {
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
    glViewport(0, 0, 64, 64);
    all(256);
    offscreen();
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2slant: exit\r\n");
    ExitProcess(42);
}
