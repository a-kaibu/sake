/*
 * wglGetProcAddress の返す glDrawRangeElementsWIN と glAddSwapHintRectWIN の答え: 誤りと、描いた画素と、二重の面の入れ替え。
 */
#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);
IMPORT void *WINAPI wglGetDefaultProcAddress(const char *name);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *out);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

typedef void(WINAPI *RangeFn)(DWORD mode, DWORD start, DWORD end, int count, DWORD type, const void *indices);
typedef void(WINAPI *HintFn)(int x, int y, int width, int height);

#define GL_TRIANGLES 4u
#define GL_POINTS 0u
#define GL_UNSIGNED_SHORT 0x1403u
#define GL_UNSIGNED_INT 0x1405u
#define GL_VERTEX_ARRAY 0x8074u
#define GL_COLOR_ARRAY 0x8076u
#define GL_COMPILE 0x1300u

static const float CORNERS[] = {-1, -1, 1, -1, 1, 1, -1, 1};
static const BYTE COLORS[] = {255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0};
static const BYTE BYTES[] = {0, 1, 2, 0, 2, 3};
static const unsigned short SHORTS[] = {0, 1, 2, 0, 2, 3};
static const DWORD LONGS[] = {0, 1, 2, 0, 2, 3};

static void verdict(const char *name) {
    line(name, glGetError());
}

static void shown(const char *name) {
    static BYTE pixels[8 * 8 * 4];
    glFinish();
    glReadPixels(0, 0, 8, 8, 0x80E1u, 0x1401u, pixels);
    dump(name, pixels, 32, 8);
}

static void ranges(RangeFn range) {
    static const struct {
        const char *name;
        DWORD mode;
        DWORD start;
        DWORD end;
        int count;
        DWORD type;
    } CASES[] = {
        {"plain", GL_TRIANGLES, 0, 3, 6, 0x1401u},
        {"shorts", GL_TRIANGLES, 0, 3, 6, GL_UNSIGNED_SHORT},
        {"longs", GL_TRIANGLES, 0, 3, 6, GL_UNSIGNED_INT},
        /* 番号が範囲の外だと、呼び出しの中で access violation になる (Windows の CI で確かめた) ので、範囲は番号より広い方だけを測る。 */
        {"wide", GL_TRIANGLES, 0, 100, 6, 0x1401u},
        {"backward", GL_TRIANGLES, 3, 0, 6, 0x1401u},
        {"backward_zero", GL_TRIANGLES, 3, 0, 0, 0x1401u},
        {"negative", GL_TRIANGLES, 0, 3, -1, 0x1401u},
        {"negative_backward", GL_TRIANGLES, 3, 0, -1, 0x1401u},
        {"mode", 100, 0, 3, 6, 0x1401u},
        {"mode_backward", 100, 3, 0, 6, 0x1401u},
        {"mode_negative", 100, 0, 3, -1, 0x1401u},
        {"type", GL_TRIANGLES, 0, 3, 6, 0x1406u},
        {"type_backward", GL_TRIANGLES, 3, 0, 6, 0x1406u},
        {"type_zero", GL_TRIANGLES, 0, 3, 0, 0x1406u},
        {"zero", GL_TRIANGLES, 0, 3, 0, 0x1401u},
    };
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        const void *indices = CASES[i].type == GL_UNSIGNED_SHORT ? (const void *)SHORTS : CASES[i].type == GL_UNSIGNED_INT ? (const void *)LONGS : (const void *)BYTES;
        glClear(GL_COLOR_BUFFER_BIT);
        range(CASES[i].mode, CASES[i].start, CASES[i].end, CASES[i].count, CASES[i].type, indices);
        verdict(CASES[i].name);
        shown(CASES[i].name);
    }
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(GL_TRIANGLES);
    range(100, 3, 0, -1, 0x1406u, BYTES);
    glEnd();
    verdict("within");
    glNewList(1, GL_COMPILE);
    range(GL_TRIANGLES, 0, 3, 6, 0x1401u, BYTES);
    verdict("compiled");
    range(100, 0, 3, 6, 0x1401u, BYTES);
    verdict("compiled_mode");
    range(GL_TRIANGLES, 3, 0, 6, 0x1401u, BYTES);
    verdict("compiled_backward");
    glEndList();
    verdict("ended");
    glClear(GL_COLOR_BUFFER_BIT);
    glCallList(1);
    verdict("called");
    shown("called");
}

static void hints(HintFn hint) {
    static const int RECTS[][4] = {{0, 0, 4, 4}, {0, 0, 0, 0}, {-1, -1, 4, 4}, {0, 0, -1, 4}, {0, 0, 4, -1}, {100, 100, 4, 4}};
    DWORD i;
    for (i = 0; i < sizeof RECTS / sizeof RECTS[0]; i++) {
        hint(RECTS[i][0], RECTS[i][1], RECTS[i][2], RECTS[i][3]);
        verdict("hint");
    }
    glBegin(GL_TRIANGLES);
    hint(0, 0, -1, -1);
    glEnd();
    verdict("hint.within");
    glNewList(2, GL_COMPILE);
    hint(0, 0, -1, -1);
    verdict("hint.compiled");
    glEndList();
    verdict("hint.ended");
    glCallList(2);
    verdict("hint.called");
}

/* 窓の画素 (左下から数えた (`x`, `y`)) の色。 */
static void seen(const char *name, HWND hwnd, HDC dc, int x, int y) {
    RECT area;
    GetClientRect(hwnd, &area);
    line(name, GetPixel(dc, x, area.bottom - 1 - y));
}

/* 全面を `red`・`green`・`blue` で消して、知らせた四角 `rects` の後に入れ替え、三つの画素を見る。 */
static void swapped(const char *name, HintFn hint, HWND hwnd, HDC dc, float red, float green, float blue, const int (*rects)[4], int count) {
    int i;
    glClearColor(1, 1, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(dc);
    glClearColor(red, green, blue, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    for (i = 0; i < count; i++) {
        hint(rects[i][0], rects[i][1], rects[i][2], rects[i][3]);
    }
    SwapBuffers(dc);
    put(name);
    put(" ");
    seen("corner", hwnd, dc, 0, 0);
    put(name);
    put(" ");
    seen("middle", hwnd, dc, 10, 10);
    put(name);
    put(" ");
    seen("far", hwnd, dc, 40, 40);
}

static void edges(HintFn hint, HWND hwnd, HDC dc) {
    static const int EMPTY[][4] = {{0, 0, 0, 0}};
    static const int THIN[][4] = {{0, 0, 0, 30}};
    static const int NEGATIVE[][4] = {{20, 20, -15, -15}};
    static const int OUTSIDE[][4] = {{500, 500, 8, 8}};
    static const int PARTLY[][4] = {{-4, -4, 16, 16}};
    static const int EMPTY_AND_ONE[][4] = {{0, 0, 0, 0}, {8, 8, 4, 4}};
    static int MANY[80][4];
    static const int HELD[][4] = {{0, 0, 4, 4}};
    int i;
    swapped("empty", hint, hwnd, dc, 0, 1, 0, EMPTY, 1);
    swapped("thin", hint, hwnd, dc, 0, 1, 0, THIN, 1);
    swapped("negative", hint, hwnd, dc, 0, 1, 0, NEGATIVE, 1);
    swapped("outside", hint, hwnd, dc, 0, 1, 0, OUTSIDE, 1);
    swapped("partly", hint, hwnd, dc, 0, 1, 0, PARTLY, 1);
    swapped("empty_and_one", hint, hwnd, dc, 0, 1, 0, EMPTY_AND_ONE, 2);
    for (i = 0; i < 80; i++) {
        MANY[i][0] = i < 2 ? 0 : 60 + i;
        MANY[i][1] = i < 2 ? 0 : 60 + i;
        MANY[i][2] = 2;
        MANY[i][3] = 2;
    }
    swapped("sixty", hint, hwnd, dc, 0, 1, 0, (const int (*)[4])MANY, 60);
    swapped("eighty", hint, hwnd, dc, 0, 1, 0, (const int (*)[4])MANY, 80);
    /* 入れ替えの前に文脈を作り直しても、知らせは残るか。 */
    {
        HGLRC first = wglGetCurrentContext();
        HGLRC second = wglCreateContext(dc);
        glClearColor(1, 1, 1, 1);
        glClear(GL_COLOR_BUFFER_BIT);
        SwapBuffers(dc);
        glClearColor(1, 0, 0, 1);
        glClear(GL_COLOR_BUFFER_BIT);
        hint(HELD[0][0], HELD[0][1], HELD[0][2], HELD[0][3]);
        wglMakeCurrent(dc, second);
        SwapBuffers(dc);
        seen("context.corner", hwnd, dc, 0, 0);
        seen("context.far", hwnd, dc, 40, 40);
        wglMakeCurrent(dc, first);
    }
    /* 知らせはリストに入るか。 */
    glNewList(5, GL_COMPILE);
    hint(0, 0, 4, 4);
    glEndList();
    swapped("listed.not_called", hint, hwnd, dc, 0, 1, 0, EMPTY, 0);
    glClearColor(1, 1, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(dc);
    glClearColor(0, 1, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    glCallList(5);
    SwapBuffers(dc);
    seen("listed.called.corner", hwnd, dc, 0, 0);
    seen("listed.called.far", hwnd, dc, 40, 40);
    /* 知らせはリストを作っている間にすぐ行うか。 */
    glClearColor(1, 1, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(dc);
    glClearColor(0, 1, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    glNewList(6, GL_COMPILE);
    hint(0, 0, 4, 4);
    glEndList();
    SwapBuffers(dc);
    seen("listed.immediate.corner", hwnd, dc, 0, 0);
    seen("listed.immediate.far", hwnd, dc, 40, 40);
    /* 作りながら行うリスト (GL_COMPILE_AND_EXECUTE) の知らせと、呼んだときの知らせ。 */
    glClearColor(1, 1, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(dc);
    glClearColor(0, 1, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    glNewList(7, 0x1301);
    hint(0, 0, 4, 4);
    glEndList();
    SwapBuffers(dc);
    seen("listed.executing.corner", hwnd, dc, 0, 0);
    seen("listed.executing.far", hwnd, dc, 40, 40);
    glClearColor(1, 1, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(dc);
    glClearColor(0, 1, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    glCallList(7);
    SwapBuffers(dc);
    seen("listed.recalled.corner", hwnd, dc, 0, 0);
    seen("listed.recalled.far", hwnd, dc, 40, 40);
    verdict("edges.error");
}

static void window(HintFn hint, HWND hwnd, HDC dc) {
    glViewport(0, 0, 100, 100);
    glClearColor(1, 0, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(dc);
    seen("window.first.in", hwnd, dc, 2, 2);
    seen("window.first.out", hwnd, dc, 20, 20);
    glClearColor(0, 1, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    hint(0, 0, 8, 8);
    SwapBuffers(dc);
    seen("window.hinted.in", hwnd, dc, 2, 2);
    seen("window.hinted.out", hwnd, dc, 20, 20);
    glClearColor(0, 0, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(dc);
    seen("window.after.in", hwnd, dc, 2, 2);
    seen("window.after.out", hwnd, dc, 20, 20);
    glClearColor(1, 1, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    hint(0, 0, 4, 4);
    hint(16, 16, 8, 8);
    SwapBuffers(dc);
    seen("window.two.first", hwnd, dc, 2, 2);
    seen("window.two.second", hwnd, dc, 20, 20);
    seen("window.two.between", hwnd, dc, 10, 10);
    verdict("window.error");
    edges(hint, hwnd, dc);
}

/* 既定の番地と、その後の最後のエラー。 */
static void defaults(void) {
    static const char *const NAMES[] = {"glDrawRangeElementsWIN", "glColorTableEXT", "glNoSuchFunction"};
    DWORD i;
    for (i = 0; i < 3; i++) {
        void *own = wglGetProcAddress(NAMES[i]);
        void *fallback;
        SetLastError(0x1234);
        fallback = wglGetDefaultProcAddress(NAMES[i]);
        line("default.error", GetLastError());
        line("default.same", fallback == own);
    }
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    HWND hwnd;
    HDC screen;
    HGLRC context;
    RangeFn range;
    HintFn hint;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 8, 8, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    context = wglCreateContext(dc);
    line("current", (DWORD)wglMakeCurrent(dc, context));
    range = (RangeFn)wglGetProcAddress("glDrawRangeElementsWIN");
    hint = (HintFn)wglGetProcAddress("glAddSwapHintRectWIN");
    glClearColor(0, 0, 0, 1);
    glEnableClientState(GL_VERTEX_ARRAY);
    glEnableClientState(GL_COLOR_ARRAY);
    glVertexPointer(2, 0x1406u, 0, CORNERS);
    glColorPointer(3, 0x1401u, 0, COLORS);
    ranges(range);
    verdict("after_ranges");
    hints(hint);
    wglMakeCurrent(NULL, NULL);
    gl_class("wglext", 0);
    hwnd = gl_window("wglext");
    ShowWindow(hwnd, 5);
    screen = GetDC(hwnd);
    line("window.format", pick(screen, PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER, 32, 0, 0) != 0);
    context = wglCreateContext(screen);
    line("window.current", (DWORD)wglMakeCurrent(screen, context));
    window((HintFn)wglGetProcAddress("glAddSwapHintRectWIN"), hwnd, screen);
    defaults();
    wglMakeCurrent(NULL, NULL);
    hint(0, 0, 4, 4);
    line("hint.without", 1);
    line("null.without", wglGetProcAddress(0) != 0);
    put("wglext: exit\r\n");
    ExitProcess(42);
}
