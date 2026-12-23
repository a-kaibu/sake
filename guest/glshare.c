/*
 * GL の面の持ち主: 二つの文脈で一つの DC を使うとき、DC のビットマップを替えたとき、二枚の面のウィンドウの入れ替え。
 *
 * - share.*: 一つ目の文脈が書いた奥行き・ステンシル・蓄積を、同じ DC の二つ目の文脈で読む。
 * - swap_bitmap.*: 文脈を付けたまま DC の選ぶビットマップを替える。どちらの面に書くか、付け直した後、大きさの違う面。
 * - sizes.*: 画素ごとに違う奥行きとステンシルを置き、面の大きさを替えて読む。
 * - raster.*: 面の高さを替えたときの、ラスタの位置と視野。
 * - maps.*: glPushAttrib は画素の表を積むか。
 * - window.*: 裏の面を消して SwapBuffers。前の面は GetPixel でも読む。入れ替えた後の裏の面、前の面への描画、重ねの面の番号、
 *   一部だけを消した絵の置き方、見えていないウィンドウ。
 */
#include "glbits.h"

IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *pixels);
IMPORT BOOL WINAPI GetClientRect(HWND window, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND window, int show);

#define GL_FRONT 0x404u
#define GL_BACK 0x405u
#define GL_PIXEL_MAP_I_TO_I 0xC70u
#define GL_PIXEL_MAP_R_TO_R 0xC76u

static void color(const char *name, float red, float green, float blue) {
    glClearColor(red, green, blue, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glFinish();
    GdiFlush();
    line(name, glGetError());
}

static void seen(const char *name, DWORD format, DWORD type) {
    DWORD value = 0xCCCCCCCCu;
    glReadPixels(1, 1, 1, 1, format, type, &value);
    line(name, *(volatile DWORD *)&value);
}

static void side(const char *name, DWORD buffer) {
    glReadBuffer(buffer);
    seen(name, GL_RGBA, GL_UNSIGNED_BYTE);
}

static void share(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc = gl_surface(32, FALSE, 8, 4, &bitmap, &pixels);
    HGLRC first;
    HGLRC second;
    line("share.format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    first = wglCreateContext(dc);
    second = wglCreateContext(dc);
    line("share.first", (DWORD)wglMakeCurrent(dc, first));
    color("share.color", 0.5f, 0.25f, 0.75f);
    glAccum(GL_LOAD, 1.0f);
    glClearDepth(0.25);
    glClearStencil(7);
    glClear(GL_DEPTH_BUFFER_BIT | GL_STENCIL_BUFFER_BIT);
    line("share.second", (DWORD)wglMakeCurrent(dc, second));
    seen("share.depth", GL_DEPTH_COMPONENT, GL_FLOAT);
    seen("share.stencil", GL_STENCIL_INDEX, GL_UNSIGNED_BYTE);
    color("share.black", 0.0f, 0.0f, 0.0f);
    glAccum(GL_RETURN, 1.0f);
    seen("share.accum", GL_RGBA, GL_UNSIGNED_BYTE);
    line("share.none", (DWORD)wglMakeCurrent(NULL, NULL));
    line("share.delete", (DWORD)wglDeleteContext(first));
    line("share.again", (DWORD)wglMakeCurrent(dc, second));
    seen("share.depth", GL_DEPTH_COMPONENT, GL_FLOAT);
    seen("share.stencil", GL_STENCIL_INDEX, GL_UNSIGNED_BYTE);
    wglMakeCurrent(NULL, NULL);
}

static void swap_bitmap(void) {
    HBITMAP bitmaps[3];
    BYTE *pixels[3];
    HDC dcs[3];
    HGLRC context;
    int i;
    for (i = 0; i < 3; i++) {
        dcs[i] = gl_surface(32, FALSE, i == 2 ? 6 : 4, i == 2 ? 3 : 2, &bitmaps[i], &pixels[i]);
    }
    /* 二つ目と三つ目のビットマップを、別の DC から外しておく。 */
    SelectObject(dcs[1], CreateBitmap(1, 1, 1, 1, NULL));
    SelectObject(dcs[2], CreateBitmap(1, 1, 1, 1, NULL));
    line("swap_bitmap.format", (DWORD)pick(dcs[0], PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    context = wglCreateContext(dcs[0]);
    line("swap_bitmap.made", (DWORD)wglMakeCurrent(dcs[0], context));
    glClearDepth(0.25);
    glClear(GL_DEPTH_BUFFER_BIT);
    for (i = 0; i < 6; i++) {
        static const int which[] = {0, 1, 1, 2, 2, 0};
        put("swap_bitmap.step");
        line("", (DWORD)i);
        if (i == 2 || i == 4) {
            line("again", (DWORD)wglMakeCurrent(dcs[0], context));
        } else {
            line("select", SelectObject(dcs[0], bitmaps[which[i]]) != NULL);
        }
        line("format", (DWORD)GetPixelFormat(dcs[0]));
        color("color", (float)(i + 1) * 0.125f, 0.0f, 1.0f);
        seen("read", GL_RGBA, GL_UNSIGNED_BYTE);
        seen("depth", GL_DEPTH_COMPONENT, GL_FLOAT);
        dump("first", pixels[0], 16, 2);
        dump("second", pixels[1], 16, 2);
        dump("third", pixels[2], 24, 3);
    }
    wglMakeCurrent(NULL, NULL);
}

/* 面の左上の `width` 列 2 行の、奥行きの 4 バイトの値とステンシルを、下の行から書き出す。面の大きくなった所は、決まった値を
 * 持たない。 */
static void planes(int width, int height) {
    DWORD depth[8 * 2];
    BYTE stencil[8 * 2];
    glPixelStorei(0xD05, 1);
    glReadPixels(0, height - 2, width, 2, GL_DEPTH_COMPONENT, GL_FLOAT, depth);
    glReadPixels(0, height - 2, width, 2, GL_STENCIL_INDEX, GL_UNSIGNED_BYTE, stencil);
    dump("sizes.depth", (const BYTE *)depth, width * 4, 2);
    dump("sizes.stencil", stencil, width, 2);
}

/* 大きさ `width` と `height` の新しい面を DC に選ぶ。 */
static BYTE *grown(HDC dc, int width, int height) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC other = gl_surface(32, FALSE, width, height, &bitmap, &pixels);
    SelectObject(other, CreateBitmap(1, 1, 1, 1, NULL));
    line("select", SelectObject(dc, bitmap) != NULL);
    return pixels;
}

static void sizes(void) {
    static const int size[][2] = {{4, 2}, {4, 3}, {6, 3}, {3, 2}, {5, 4}};
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc = gl_surface(32, FALSE, 4, 2, &bitmap, &pixels);
    HGLRC context;
    int i;
    int j;
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    context = wglCreateContext(dc);
    line("sizes.made", (DWORD)wglMakeCurrent(dc, context));
    glEnable(0xB71);
    glDepthFunc(0x207);
    for (i = 0; i < 5; i++) {
        int width = size[i][0];
        int height = size[i][1];
        int known = i > 0 && size[i - 1][0] < width ? size[i - 1][0] : width;
        float depth[8 * 4];
        BYTE stencil[8 * 4];
        line("sizes.width", (DWORD)width);
        line("sizes.height", (DWORD)height);
        if (i > 0) {
            grown(dc, width, height);
            if (i & 1) {
                line("sizes.again", (DWORD)wglMakeCurrent(dc, context));
            }
            planes(known, height);
        }
        for (j = 0; j < width * height; j++) {
            ((volatile float *)depth)[j] = (float)(i * 32 + j + 1) * (1.0f / 256.0f);
            ((volatile BYTE *)stencil)[j] = (BYTE)(i * 32 + j + 1);
        }
        glPixelStorei(0xCF5, 1);
        glDrawPixels(width, height, GL_DEPTH_COMPONENT, GL_FLOAT, depth);
        glDrawPixels(width, height, GL_STENCIL_INDEX, GL_UNSIGNED_BYTE, stencil);
        planes(known, height);
    }
    line("sizes.error", glGetError());
    wglMakeCurrent(NULL, NULL);
}

/* 今のラスタの位置と、視野と、はさみの範囲。 */
static void where(const char *name) {
    float moved[4];
    int area[4];
    put(name);
    glGetFloatv(0xB07, moved);
    dump(".raster", (const BYTE *)moved, 16, 1);
    glGetIntegerv(0xBA2, area);
    dump("viewport", (const BYTE *)area, 16, 1);
    glGetIntegerv(0xC10, area);
    dump("scissor", (const BYTE *)area, 16, 1);
}

/* 面の高さを替えたときの、ラスタの位置に描いた一画素の所。`again` なら文脈を付け直す。 */
static void raster(BOOL moved, BOOL again) {
    static const int size[][2] = {{3, 4}, {3, 6}, {4, 6}, {4, 3}, {3, 3}, {3, 5}};
    static const DWORD white = 0xFFFFFFFFu;
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc = gl_surface(32, FALSE, 3, 4, &bitmap, &pixels);
    HGLRC context;
    int i;
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 0);
    context = wglCreateContext(dc);
    line("raster.moved", (DWORD)moved);
    line("raster.again", (DWORD)again);
    line("raster.made", (DWORD)wglMakeCurrent(dc, context));
    if (moved) {
        glBitmap(0, 0, 0.0f, 0.0f, 1.0f, 1.0f, NULL);
    }
    for (i = 0; i < 6; i++) {
        if (i > 0) {
            pixels = grown(dc, size[i][0], size[i][1]);
            if (again) {
                wglMakeCurrent(dc, context);
            }
        }
        where("raster.before");
        glClear(GL_COLOR_BUFFER_BIT);
        glDrawPixels(1, 1, GL_RGBA, GL_UNSIGNED_BYTE, &white);
        glFinish();
        dump("raster.pixels", pixels, size[i][0] * 4, size[i][1]);
        where("raster.after");
    }
    line("raster.error", glGetError());
    wglMakeCurrent(NULL, NULL);
}

/* 今のラスタの位置。 */
static void position(const char *name) {
    float moved[4];
    glGetFloatv(0xB07, moved);
    dump(name, (const BYTE *)moved, 16, 1);
}

static void nudge(float right, float up) {
    glBitmap(0, 0, 0.0f, 0.0f, right, up, NULL);
}

/* 文脈を付け直したときと、状態を退けている間に面の高さが変わったときの、ラスタの位置。 */
static void rebinding(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC low = gl_surface(32, FALSE, 3, 4, &bitmap, &pixels);
    HDC high = gl_surface(32, FALSE, 3, 7, &bitmap, &pixels);
    HGLRC context;
    HGLRC copy;
    pick(low, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 0);
    pick(high, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 0);
    context = wglCreateContext(low);
    copy = wglCreateContext(low);
    line("rebind.made", (DWORD)wglMakeCurrent(low, context));
    nudge(1.25f, 1.5f);
    position("rebind.moved");
    wglMakeCurrent(low, context);
    position("rebind.same");
    nudge(1.0f, 1.5f);
    wglMakeCurrent(NULL, NULL);
    line("rebind.copied", (DWORD)wglCopyContext(context, copy, 1));
    wglMakeCurrent(low, context);
    position("rebind.released");
    nudge(1.0f, 1.5f);
    wglMakeCurrent(high, context);
    position("rebind.high");
    nudge(1.0f, 1.5f);
    wglMakeCurrent(high, copy);
    position("rebind.copy");
    wglMakeCurrent(high, context);
    position("rebind.back");
    nudge(1.0f, 1.5f);
    glPushAttrib(1);
    grown(high, 3, 5);
    position("rebind.shrunk");
    nudge(1.0f, 0.25f);
    glPopAttrib();
    position("rebind.popped");
    glPushAttrib(1);
    nudge(0.0f, 0.5f);
    wglMakeCurrent(high, context);
    position("rebind.pushed");
    glPopAttrib();
    position("rebind.popped_again");
    grown(high, 3, 8);
    grown(high, 3, 6);
    wglMakeCurrent(high, context);
    position("rebind.twice");
    nudge(0.0f, 1.5f);
    grown(high, 3, 9);
    line("rebind.copied", (DWORD)wglCopyContext(context, copy, 1));
    position("rebind.taller");
    grown(high, 4, 5);
    wglMakeCurrent(high, wglCreateContext(high));
    where("rebind.fresh");
    wglMakeCurrent(high, context);
    nudge(0.0f, -20.0f);
    position("rebind.below");
    wglMakeCurrent(NULL, NULL);
    wglMakeCurrent(high, copy);
    position("rebind.copy");
    line("rebind.error", glGetError());
    wglMakeCurrent(NULL, NULL);
}

static void maps(void) {
    static const DWORD masks[] = {0x20u, 0xFFFFFu};
    static const float before[] = {0.25f, 0.5f};
    static const float after[] = {0.75f, 1.0f, 0.125f};
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc = gl_surface(32, FALSE, 8, 4, &bitmap, &pixels);
    int i;
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    line("maps.made", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    for (i = 0; i < 2; i++) {
        float values[4] = {-1.0f, -1.0f, -1.0f, -1.0f};
        int size = -1;
        glPixelMapfv(GL_PIXEL_MAP_R_TO_R, 2, before);
        glPushAttrib(masks[i]);
        glPixelMapfv(GL_PIXEL_MAP_R_TO_R, 3, after);
        glPopAttrib();
        glGetIntegerv(0xCB6, &size);
        glGetPixelMapfv(GL_PIXEL_MAP_R_TO_R, values);
        line("maps.size", (DWORD)size);
        dump("maps.values", (const BYTE *)values, 16, 1);
    }
    for (i = 0; i < 4; i++) {
        static const DWORD longs[] = {0u, 0x80000000u, 0xFFFFFFFFu, 0x12345678u};
        static const WORD shorts[] = {0, 0x8000u, 0xFFFFu, 0x1234u};
        DWORD name = i & 1 ? GL_PIXEL_MAP_R_TO_R : GL_PIXEL_MAP_I_TO_I;
        DWORD wide[4];
        WORD narrow[4];
        if (i < 2) {
            glPixelMapuiv(name, 4, longs);
        } else {
            glPixelMapusv(name, 4, shorts);
        }
        glGetPixelMapuiv(name, wide);
        glGetPixelMapusv(name, narrow);
        dump("maps.longs", (const BYTE *)wide, 16, 1);
        dump("maps.shorts", (const BYTE *)narrow, 8, 1);
    }
    line("maps.error", glGetError());
    wglMakeCurrent(NULL, NULL);
}

static void both(HDC dc) {
    side("back", GL_BACK);
    side("front", GL_FRONT);
    line("pixel", GetPixel(dc, 5, 5));
}

static void window(const char *name, BOOL visible) {
    HWND hwnd = gl_window("SakeGlShare");
    HDC dc;
    RECT client;
    int i;
    if (visible) {
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
    }
    dc = GetDC(hwnd);
    put(name);
    line(".format", (DWORD)pick(dc, PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER, 32, PFD_TYPE_RGBA, 0));
    line("made", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDrawBuffer(GL_FRONT);
    color("front", 0.0f, 0.0f, 1.0f);
    glDrawBuffer(GL_BACK);
    color("cleared", 1.0f, 0.0f, 0.0f);
    both(dc);
    line("swapped", (DWORD)SwapBuffers(dc));
    both(dc);
    color("green", 0.0f, 1.0f, 0.0f);
    line("overlay", (DWORD)wglSwapLayerBuffers(dc, 2));
    both(dc);
    line("main", (DWORD)wglSwapLayerBuffers(dc, 1));
    both(dc);
    GetClientRect(hwnd, &client);
    line("height", (DWORD)client.bottom);
    glEnable(GL_SCISSOR_TEST);
    glScissor(10, 20, 30, 40);
    color("corner", 0.0f, 1.0f, 1.0f);
    glDisable(GL_SCISSOR_TEST);
    line("swapped", (DWORD)SwapBuffers(dc));
    for (i = 0; i < 4; i++) {
        int x = i & 1 ? 39 : 10;
        int y = client.bottom - 1 - (i & 2 ? 59 : 20);
        line("in", GetPixel(dc, x, y));
        line("beside", GetPixel(dc, i & 1 ? x + 1 : x - 1, y));
        line("over", GetPixel(dc, x, i & 2 ? y - 1 : y + 1));
    }
    wglMakeCurrent(NULL, NULL);
    DestroyWindow(hwnd);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("class", gl_class("SakeGlShare", 0x20u) != 0);
    share();
    swap_bitmap();
    sizes();
    raster(FALSE, FALSE);
    raster(FALSE, TRUE);
    raster(TRUE, FALSE);
    raster(TRUE, TRUE);
    rebinding();
    maps();
    window("window", TRUE);
    window("hidden", FALSE);
    ExitProcess(42);
}
