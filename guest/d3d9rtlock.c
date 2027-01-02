/*
 * Lock できる描く先の面 (CreateRenderTarget の lockable) の LockRect・GetDC の答えと画素。
 *
 * 描いた画素を Lock で読み、Lock と GetDC で書いた画素を GetRenderTargetData で読み返す。
 */
#include "d3d9target.h"

#define READONLY 0x10u
#define NOSYSLOCK 0x800u
#define DISCARD 0x2000u
#define NOOVERWRITE 0x1000u
#define DONOTWAIT 0x4000u

static void *copy;
static void *copies[2];

static void *made(DWORD w, DWORD h, DWORD format, DWORD samples) {
    void *surface = NULL;
    DWORD hr = SLOT(CALL8, dev, DEVICE9_CREATE_RENDER_TARGET)(dev, w, h, format, samples, 0, 1, (DWORD)&surface, 0);
    line("create", hr);
    return surface;
}

/* 描く先の面の画素を写して、左上の 4 画素と 64x48 の要約を書く。 */
static void look(const char *name, void *surface) {
    DWORD locked[2] = {0, 0};
    DWORD some[4];
    DWORD hash = 0x811C9DC5u;
    DWORD x, y;
    DWORD hr = SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)surface, (DWORD)copy);
    if (hr == 0) {
        hr = SLOT(CALL3, copy, SURFACE9_LOCK_RECT)(copy, (DWORD)locked, 0, READONLY);
    }
    if (hr != 0) {
        line(name, hr);
        return;
    }
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 64; x++) {
            hash = (hash ^ (*(DWORD *)(locked[1] + y * locked[0] + 4 * x) & 0xFFFFFFu)) * 0x01000193u;
        }
    }
    for (x = 0; x < 4; x++) {
        some[x] = *(DWORD *)(locked[1] + (2 + x) * locked[0] + 4 * (1 + 3 * x)) & 0xFFFFFFu;
    }
    SLOT(CALL0, copy, SURFACE9_UNLOCK_RECT)(copy);
    d3d_words(name, hash, some, 4);
}

static DWORD lock(void *surface, DWORD *locked, const RECT *rect, DWORD flags) {
    return SLOT(CALL3, surface, SURFACE9_LOCK_RECT)(surface, (DWORD)locked, (DWORD)rect, flags);
}

static DWORD unlock(void *surface) {
    return SLOT(CALL0, surface, SURFACE9_UNLOCK_RECT)(surface);
}

static void set_target(void *surface) {
    line("set.target", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)surface));
}

/* 場面の中で描いて、描く呼び出しの答えを返す。 */
static DWORD scene(DWORD color) {
    static const float place[4] = {4.0f, 4.0f, 20.0f, 20.0f};
    static const float tex[4] = {0.0f, 0.0f, 1.0f, 1.0f};
    DWORD hr;
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    hr = draw_quad(place, tex, color);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    return hr;
}

static void put_words(DWORD *locked, DWORD left, DWORD top, DWORD w, DWORD h, DWORD color) {
    DWORD x, y;
    for (y = top; y < top + h; y++) {
        for (x = left; x < left + w; x++) {
            *(DWORD *)(locked[1] + y * locked[0] + 4 * x) = color + x + 256 * y;
        }
    }
}

static void locks(DWORD format) {
    static const RECT part = {8, 12, 24, 20};
    static const RECT outside = {60, 40, 70, 50};
    static const DWORD flags[] = {0, READONLY, NOSYSLOCK, DISCARD, NOOVERWRITE, DONOTWAIT, 0x8000u};
    void *surface;
    DWORD locked[2] = {0, 0};
    DWORD i;
    line("format", format);
    copy = copies[format == D3DFMT_A8R8G8B8];
    surface = made(64, 48, format, 0);
    if (surface == NULL) {
        return;
    }
    set_target(surface);
    clear_target(0xFF102030u);
    line("draw", scene(0xFF405060u));
    look("drawn", surface);
    line("lock", lock(surface, locked, 0, READONLY));
    line("pitch", locked[0]);
    line("word 0", *(DWORD *)locked[1] & 0xFFFFFFu);
    line("word 10,10", *(DWORD *)(locked[1] + 10 * locked[0] + 40) & 0xFFFFFFu);
    line("again", lock(surface, locked, 0, 0));
    line("unlock", unlock(surface));
    line("unlock again", unlock(surface));
    /* 書いた画素は残り、描き足した画素と混ざる。 */
    line("lock", lock(surface, locked, 0, 0));
    put_words(locked, 0, 0, 8, 8, 0x00200000u);
    unlock(surface);
    look("written", surface);
    line("draw", scene(0xFF708090u));
    look("drawn over", surface);
    locked[0] = 0;
    locked[1] = 0;
    line("lock part", lock(surface, locked, &part, 0));
    line("pitch", locked[0]);
    line("first", *(DWORD *)locked[1] & 0xFFFFFFu);
    *(DWORD *)locked[1] = 0x00ABCDEFu;
    line("unlock", unlock(surface));
    look("part", surface);
    /* 失敗した Lock が出力先に何を書くか。 */
    locked[0] = 0x55555555u;
    locked[1] = 0x66666666u;
    line("lock outside", lock(surface, locked, &outside, 0));
    line("pitch left", locked[0]);
    line("bits left", locked[1]);
    line("unlock outside", unlock(surface));
    locked[0] = 0x55555555u;
    locked[1] = 0x66666666u;
    line("lock nooverwrite", lock(surface, locked, 0, NOOVERWRITE));
    line("pitch left", locked[0]);
    line("bits left", locked[1]);
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        DWORD hr;
        line("flags", flags[i]);
        hr = lock(surface, locked, 0, flags[i]);
        line("lock", hr);
        if (hr == 0) {
            put_words(locked, 32 + i, 30, 1, 4, 0x00300000u);
            unlock(surface);
        }
        look("after", surface);
    }
    /* Lock している間の塗りと描画。 */
    line("lock", lock(surface, locked, 0, 0));
    line("clear while locked", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0xFF112233u, 0x3F800000u, 0));
    line("word 0", *(DWORD *)locked[1] & 0xFFFFFFu);
    line("draw while locked", scene(0xFF0000FFu));
    line("word 10,10", *(DWORD *)(locked[1] + 10 * locked[0] + 40) & 0xFFFFFFu);
    line("unlock", unlock(surface));
    look("after locked", surface);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)target);
    d3d_release("surface.release", surface);
}

static void contexts(void) {
    static const RECT box = {2, 2, 10, 6};
    void *surface = made(64, 48, D3DFMT_X8R8G8B8, 0);
    DWORD dc = 0, other = 0;
    DWORD locked[2] = {0, 0};
    HBRUSH brush;
    if (surface == NULL) {
        return;
    }
    set_target(surface);
    clear_target(0xFF102030u);
    line("get dc", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc));
    line("get dc again", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&other));
    line("lock with dc", lock(surface, locked, 0, 0));
    line("pixel", GetPixel((HDC)dc, 1, 1));
    brush = CreateSolidBrush(0x00332211u);
    FillRect((HDC)dc, &box, brush);
    DeleteObject(brush);
    line("release dc", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, dc));
    line("release dc again", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, dc));
    look("dc written", surface);
    line("draw", scene(0xFF708090u));
    line("get dc", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc));
    line("pixel", GetPixel((HDC)dc, 10, 10));
    line("release dc", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, dc));
    line("get dc", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc));
    line("draw with dc", scene(0xFF0000FFu));
    line("clear with dc", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0xFF445566u, 0x3F800000u, 0));
    line("pixel", GetPixel((HDC)dc, 10, 10));
    line("pixel 40", GetPixel((HDC)dc, 40, 40));
    line("release dc", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, dc));
    look("after dc", surface);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)target);
    d3d_release("surface.release", surface);
}

/* 持っている間の CPU の書き込みと、装置の塗りと描画の順。 */
static void mix(void) {
    static const RECT box = {0, 0, 4, 2};
    static const RECT later = {40, 0, 44, 2};
    void *surface = made(64, 48, D3DFMT_X8R8G8B8, 0);
    DWORD dc = 0;
    DWORD locked[2] = {0, 0};
    HBRUSH brush;
    if (surface == NULL) {
        return;
    }
    copy = copies[0];
    set_target(surface);
    clear_target(0xFF102030u);
    /* 描く前の書き込みと、描いた後の書き込みを、描く矩形の内と外に置く。 */
    line("lock", lock(surface, locked, 0, 0));
    put_words(locked, 8, 8, 2, 2, 0x00200000u);
    put_words(locked, 40, 8, 2, 2, 0x00210000u);
    line("draw while locked", scene(0xFF708090u));
    put_words(locked, 12, 8, 2, 2, 0x00220000u);
    put_words(locked, 44, 8, 2, 2, 0x00230000u);
    line("seen", *(DWORD *)(locked[1] + 10 * locked[0] + 40) & 0xFFFFFFu);
    line("unlock", unlock(surface));
    look("draw mixed", surface);
    line("lock", lock(surface, locked, 0, READONLY));
    for (dc = 8; dc < 48; dc += 4) {
        line("word", *(DWORD *)(locked[1] + 8 * locked[0] + 4 * dc) & 0xFFFFFFu);
    }
    unlock(surface);
    /* 読むだけの Lock の間の塗り。 */
    line("lock", lock(surface, locked, 0, READONLY));
    clear_target(0xFF556677u);
    line("seen", *(DWORD *)locked[1] & 0xFFFFFFu);
    line("unlock", unlock(surface));
    look("readonly cleared", surface);
    /* Lock している面を読み戻し、読み戻した後の中身を見る。 */
    line("lock", lock(surface, locked, 0, 0));
    *(DWORD *)locked[1] = 0x00ABCDEFu;
    line("read while locked", SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)surface, (DWORD)copy));
    line("unlock", unlock(surface));
    look("after read", surface);
    /* DC を持つ間の塗り。 */
    clear_target(0xFF102030u);
    brush = CreateSolidBrush(0x00332211u);
    line("get dc", SLOT(CALL1, surface, SURFACE9_GET_DC)(surface, (DWORD)&dc));
    FillRect((HDC)dc, &box, brush);
    line("clear with dc", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0xFF445566u, 0x3F800000u, 0));
    FillRect((HDC)dc, &later, brush);
    line("pixel", GetPixel((HDC)dc, 1, 1));
    line("pixel", GetPixel((HDC)dc, 10, 10));
    line("release dc", SLOT(CALL1, surface, SURFACE9_RELEASE_DC)(surface, dc));
    DeleteObject(brush);
    look("dc mixed", surface);
    SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)target);
    d3d_release("surface.release", surface);
}

static void pitches(void) {
    static const DWORD widths[] = {1, 2, 3, 5, 6, 9, 17, 33};
    static const DWORD formats[] = {D3DFMT_X8R8G8B8, 23u /* R5G6B5 */};
    DWORD i, k;
    for (k = 0; k < 2; k++) {
        for (i = 0; i < sizeof widths / sizeof widths[0]; i++) {
            DWORD locked[2] = {0, 0};
            void *surface = made(widths[i], 3, formats[k], 0);
            if (surface != NULL) {
                line("width", widths[i]);
                lock(surface, locked, 0, 0);
                line("pitch", locked[0]);
                unlock(surface);
                d3d_release("surface.release", surface);
            }
        }
    }
}

static void shapes(void) {
    void *surface;
    DWORD locked[2] = {0, 0};
    surface = made(17, 5, D3DFMT_X8R8G8B8, 0);
    if (surface != NULL) {
        line("lock", lock(surface, locked, 0, 0));
        line("pitch", locked[0]);
        unlock(surface);
        d3d_release("surface.release", surface);
    }
    surface = made(64, 48, D3DFMT_X8R8G8B8, 2);
    if (surface != NULL) {
        line("lock", lock(surface, locked, 0, 0));
        unlock(surface);
        d3d_release("surface.release", surface);
    }
    surface = made(16, 16, 23u /* R5G6B5 */, 0);
    if (surface != NULL) {
        line("lock", lock(surface, locked, 0, 0));
        line("pitch", locked[0]);
        unlock(surface);
        d3d_release("surface.release", surface);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9rtlock: start\r\n");
    open_device(64, 48);
    line("copy", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 64, 48, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&copies[0], 0));
    line("copy", SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 64, 48, D3DFMT_A8R8G8B8, SYSTEMMEM, (DWORD)&copies[1], 0));
    copy = copies[0];
    locks(D3DFMT_X8R8G8B8);
    locks(D3DFMT_A8R8G8B8);
    copy = copies[0];
    contexts();
    shapes();
    pitches();
    mix();
    d3d_release("copy.release", copies[0]);
    d3d_release("copy.release", copies[1]);
    close_device();
    put("d3d9rtlock: end\r\n");
    ExitProcess(42);
}
