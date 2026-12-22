/*
 * Direct3D 8 のマウスの印と画面の写しのシナリオ (d3d8)。前面の窓の装置で、SetCursorProperties・ShowCursor・SetCursorPosition の答えと、
 * GetCursor・GetCursorPos・GetIconInfo で見える印・位置・絵、GetFrontBuffer が写す画面の画素を書く。
 */
#include "d3d8dev.h"
#include "input.h"
#include "gdi.h"

typedef struct {
    BOOL is_icon;
    DWORD x, y;
    HBITMAP mask, color;
} PARTS;

IMPORT BOOL WINAPI GetIconInfo(HCURSOR cursor, PARTS *parts);
IMPORT HCURSOR WINAPI CreateCursor(HINSTANCE instance, int x, int y, int w, int h, const void *and_plane, const void *xor_plane);
IMPORT HCURSOR WINAPI GetCursor(void);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG size, LPVOID out);

static HWND shown;
static HCURSOR first;
static DWORD setcursors;

static LRESULT CALLBACK watch(HWND hwnd, UINT message, WPARAM wp, LPARAM lp) {
    if (message == 0x20) {
        setcursors++;
    }
    return DefWindowProcA(hwnd, message, wp, lp);
}

static void pump(void) {
    MSG msg;
    DWORD i;
    for (i = 0; i < 60; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
        if (i < 3) {
            Sleep(20);
        }
    }
}

/* 溜まったメッセージを処理せずに見る、今の印: NULL か、初めの矢印か、前に見た印と同じか。 */
static void now(const char *name, DWORD answer) {
    static HCURSOR before;
    HCURSOR seen = GetCursor();
    DWORD got[3];
    got[0] = seen == NULL;
    got[1] = seen == first;
    got[2] = seen == before;
    before = seen;
    d3d_words(name, answer, got, 3);
}

/* 今の印の形: 起点と、マスクと色の絵の大きさと初めの行の語。 */
static void shape(const char *name) {
    static DWORD bytes[64 * 64];
    HCURSOR seen = GetCursor();
    PARTS parts = {0, 0, 0, NULL, NULL};
    DWORD form[6] = {0, 0, 0, 0, 0, 0};
    DWORD got[3];
    LONG n;
    if (seen == first || seen == NULL) {
        line("shape.none", 0);
        return;
    }
    got[0] = (DWORD)GetIconInfo(seen, &parts);
    got[1] = parts.x;
    got[2] = parts.y;
    d3d_words(name, (DWORD)parts.is_icon, got, 3);
    if (parts.mask != NULL) {
        GetObjectA(parts.mask, sizeof form, form);
        d3d_words("mask", 0, form, 5);
        n = GetBitmapBits(parts.mask, 512, bytes);
        d3d_words("mask.bits", (DWORD)n, bytes, 32);
    }
    if (parts.color != NULL) {
        GetObjectA(parts.color, sizeof form, form);
        d3d_words("color", 0, form, 5);
        n = GetBitmapBits(parts.color, sizeof bytes, bytes);
        d3d_words("color.bits", (DWORD)n, bytes, 40);
    }
}

static void *image(DWORD w, DWORD h, DWORD color) {
    void *made = NULL;
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, w, h, 21, (DWORD)&made);
    SLOT(CALL3, made, SURFACE8_LOCK_RECT)(made, (DWORD)locked, 0, 0);
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            ((DWORD *)(locked[1] + y * locked[0]))[x] = (x + y) % 3 == 0 ? color & 0xFFFFFFu : color + (x << 8 | y) + (x % 4 == 3 ? 0x81000000u : 0);
        }
    }
    SLOT(CALL0, made, SURFACE8_UNLOCK_RECT)(made);
    return made;
}

static void properties(void) {
    static const DWORD sizes[][2] = {{32, 32}, {16, 16}, {64, 64}, {32, 16}};
    DWORD i;
    line("show", call1(DEVICE8_SHOW_CURSOR, 1));
    line("hide", call1(DEVICE8_SHOW_CURSOR, 0));
    for (i = 0; i < COUNT(sizes); i++) {
        void *made = image(sizes[i][0], sizes[i][1], 0xFF400000u);
        d3d_words("set", call3(DEVICE8_SET_CURSOR_PROPERTIES, 3 + i, 5, (DWORD)made), sizes[i], 2);
            now("show", call1(DEVICE8_SHOW_CURSOR, 1));
        shape("shape");
            now("kept", 0);
        line("show.again", call1(DEVICE8_SHOW_CURSOR, 1));
        line("hide", call1(DEVICE8_SHOW_CURSOR, 0));
            line("hide.again", call1(DEVICE8_SHOW_CURSOR, 0));
        d3d_release("release", made);
    }
}

/* 印を替えた後の答え: ソフトが SetCursor で替えた印、見せたまま据えた別の絵、放した後の絵。 */
static void turns(void) {
    void *a = image(32, 32, 0xFF400000u);
    void *b = image(16, 16, 0xFF004000u);
    now("turn.set", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)a));
    now("turn.show", call1(DEVICE8_SHOW_CURSOR, 1));
    now("turn.other", call3(DEVICE8_SET_CURSOR_PROPERTIES, 1, 2, (DWORD)b));
    shape("turn.shape");
    now("turn.show.other", call1(DEVICE8_SHOW_CURSOR, 1));
    shape("turn.shape");
    SetCursor(first);
    now("arrow", 0);
    now("arrow.show", call1(DEVICE8_SHOW_CURSOR, 1));
    SetCursor(first);
    now("arrow.hide", call1(DEVICE8_SHOW_CURSOR, 0));
    now("arrow.hide.again", call1(DEVICE8_SHOW_CURSOR, 0));
    now("null.show", call1(DEVICE8_SHOW_CURSOR, 1));
    SetCursor(NULL);
    now("null.hide", call1(DEVICE8_SHOW_CURSOR, 0));
    SetCursor(first);
    now("arrow.set", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)a));
    now("arrow.bad", call3(DEVICE8_SET_CURSOR_PROPERTIES, 40, 0, (DWORD)a));
    now("two.show", call1(DEVICE8_SHOW_CURSOR, 2));
    now("two.hide", call1(DEVICE8_SHOW_CURSOR, 0));
    d3d_release("turn.release", a);
    d3d_release("turn.release", b);
}

/* 透ける度合いの境: 32x32 の絵の 256 個のアルファ。見せた印の色の語が 0 でないか。 */
static void shades(void) {
    static DWORD bytes[1024];
    void *made = image(32, 32, 0);
    DWORD locked[2] = {0, 0};
    PARTS parts = {0, 0, 0, NULL, NULL};
    DWORD i;
    SLOT(CALL3, made, SURFACE8_LOCK_RECT)(made, (DWORD)locked, 0, 0);
    for (i = 0; i < 1024; i++) {
        ((DWORD *)(locked[1] + i / 32 * locked[0]))[i % 32] = (i & 255) << 24 | (i < 512 ? 0x123456u : 0);
    }
    SLOT(CALL0, made, SURFACE8_UNLOCK_RECT)(made);
    line("shades", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)made));
    call1(DEVICE8_SHOW_CURSOR, 1);
    GetIconInfo(GetCursor(), &parts);
    GetBitmapBits(parts.color, sizeof bytes, bytes);
    for (i = 0; i < 24; i++) {
        d3d_words("shade", i, bytes + i * 32, 32);
    }
    GetBitmapBits(parts.mask, 128, bytes);
    d3d_words("shade.mask", 0, bytes, 32);
    call1(DEVICE8_SHOW_CURSOR, 0);
    d3d_release("shades.release", made);
}

/* 失敗した SetCursorProperties の後に、前の印が残るか。 */
static void failures(void) {
    static const DWORD sizes[][2] = {{32, 32}, {24, 32}, {32, 24}, {1, 1}, {2, 64}, {128, 128}, {256, 256}, {512, 512}, {1024, 32}};
    static const DWORD spots[][2] = {{32, 0}, {0, 32}, {31, 31}, {0xFFFFFFFFu, 0}, {0, 0xFFFFFFFFu}};
    static const DWORD formats[] = {21, 22, 25, 26, 23, 20};
    void *good = image(32, 32, 0xFF400000u);
    DWORD i;
    line("fail.null", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, 0));
    now("fail.null.none", call1(DEVICE8_SHOW_CURSOR, 1));
    line("fail.good", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good));
    now("fail.good", call1(DEVICE8_SHOW_CURSOR, 1));
    line("fail.null", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, 0));
    now("fail.null", call1(DEVICE8_SHOW_CURSOR, 1));
    SetCursor(first);
    for (i = 0; i < COUNT(spots); i++) {
        d3d_words("spot.good", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good), &i, 1);
        line("spot", call3(DEVICE8_SET_CURSOR_PROPERTIES, spots[i][0], spots[i][1], (DWORD)good));
        now("spot.show", call1(DEVICE8_SHOW_CURSOR, 1));
        now("spot.show.again", call1(DEVICE8_SHOW_CURSOR, 1));
        SetCursor(first);
    }
    for (i = 0; i < COUNT(sizes); i++) {
        void *made = image(sizes[i][0], sizes[i][1], 0xFF400000u);
        d3d_words("size.good", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good), sizes[i], 2);
        line("size", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)made));
        now("size.show", call1(DEVICE8_SHOW_CURSOR, 1));
        now("size.show.again", call1(DEVICE8_SHOW_CURSOR, 1));
        SetCursor(first);
        d3d_release("size.release", made);
    }
    for (i = 0; i < COUNT(formats); i++) {
        void *made = NULL;
        DWORD hr = SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 32, 32, formats[i], (DWORD)&made);
        d3d_words("form", hr, &formats[i], 1);
        if (made == NULL) {
            continue;
        }
        call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good);
        line("form.set", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)made));
        now("form.show", call1(DEVICE8_SHOW_CURSOR, 1));
        now("form.show.again", call1(DEVICE8_SHOW_CURSOR, 1));
        SetCursor(first);
        d3d_release("form.release", made);
    }
    d3d_release("fail.release", good);
}

/* 見せている間に失敗した SetCursorProperties と、GetIconInfo が答える白黒の印と、無い印。 */
static void rest(void) {
    static const BYTE and_plane[8] = {0x0F, 0xA0, 0xF0, 0x50, 0x33, 0xF0, 0xCC, 0x30};
    static const BYTE xor_plane[8] = {0x55, 0x10, 0xAA, 0x20, 0x0F, 0x30, 0xF0, 0x40};
    void *good = image(32, 32, 0xFF400000u);
    HCURSOR made = CreateCursor(GetModuleHandleA(NULL), 2, 1, 12, 4, and_plane, xor_plane);
    POINT got = {0, 0};
    POINT at = {40, 30};
    PARTS parts = {7, 7, 7, NULL, NULL};
    DWORD i;
    now("rest.good", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good));
    now("rest.show", call1(DEVICE8_SHOW_CURSOR, 1));
    now("rest.bad", call3(DEVICE8_SET_CURSOR_PROPERTIES, 40, 0, (DWORD)good));
    now("rest.bad.show", call1(DEVICE8_SHOW_CURSOR, 1));
    now("rest.bad.hide", call1(DEVICE8_SHOW_CURSOR, 0));
    SetCursor(first);
    now("rest.bad.again", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good));
    now("rest.shown", call1(DEVICE8_SHOW_CURSOR, 1));
    ClientToScreen(shown, &at);
    for (i = 0; i < 3; i++) {
        DWORD words[2];
        call3(DEVICE8_SET_CURSOR_POSITION, (DWORD)at.x + 10 * i, (DWORD)at.y + 7 * i, i);
        GetCursorPos(&got);
        words[0] = (DWORD)(got.x - at.x);
        words[1] = (DWORD)(got.y - at.y);
        d3d_words("rest.moved", i, words, 2);
    }
    call1(DEVICE8_SHOW_CURSOR, 0);
    call3(DEVICE8_SET_CURSOR_POSITION, (DWORD)at.x + 70, (DWORD)at.y + 70, 0);
    GetCursorPos(&got);
    line("rest.moved.hidden", (DWORD)(got.x - at.x));
    SetCursor(made);
    shape("rest.mono");
    SetCursor(first);
    SetLastError(77);
    line("rest.info.null", (DWORD)GetIconInfo(NULL, &parts));
    line("rest.info.null.error", GetLastError());
    SetLastError(77);
    line("rest.info.bad", (DWORD)GetIconInfo((HCURSOR)0x12345, &parts));
    line("rest.info.bad.error", GetLastError());
    d3d_words("rest.info.parts", (DWORD)parts.is_icon, &parts.x, 4);
    d3d_release("rest.release", good);
}

/* 裏の面を塗って出し、画面の写しの窓の中と外の画素を書く。 */
static void front(void) {
    DWORD mode[4] = {0, 0, 0, 0};
    DWORD locked[2] = {0, 0};
    DWORD got[4];
    POINT at = {0, 0};
    void *made = NULL;
    DWORD i;
    call1(DEVICE8_GET_DISPLAY_MODE, (DWORD)mode);
    ClientToScreen(shown, &at);
    for (i = 0; i < 3; i++) {
        clear(1, 0x80112233u + i * 0x20101u, ONE, 0);
        line("present", SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, 0, 0, 0));
        pump();
        Sleep(60);
    }
    SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, mode[0] + 8, mode[1] + 4, 21, (DWORD)&made);
    SLOT(CALL3, made, SURFACE8_LOCK_RECT)(made, (DWORD)locked, 0, 0);
    ((DWORD *)locked[1])[mode[0]] = 0xCCCCCCCCu;
    ((DWORD *)(locked[1] + mode[1] * locked[0]))[0] = 0xCCCCCCCCu;
    SLOT(CALL0, made, SURFACE8_UNLOCK_RECT)(made);
    line("front", call1(DEVICE8_GET_FRONT_BUFFER, (DWORD)made));
    SLOT(CALL3, made, SURFACE8_LOCK_RECT)(made, (DWORD)locked, 0, 0x10);
    got[0] = ((DWORD *)(locked[1] + ((DWORD)at.y + 5) * locked[0]))[at.x + 5];
    got[1] = ((DWORD *)(locked[1] + ((DWORD)at.y + 200) * locked[0]))[at.x + 300];
    got[2] = ((DWORD *)locked[1])[mode[0]];
    got[3] = ((DWORD *)(locked[1] + mode[1] * locked[0]))[0];
    d3d_words("front.pixels", 0, got, 4);
    SLOT(CALL0, made, SURFACE8_UNLOCK_RECT)(made);
    d3d_release("front.release", made);
    line("front.target", SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, mode[0] + 8, mode[1] + 4, 21, 0, 1, (DWORD)&made));
    line("front.target.got", call1(DEVICE8_GET_FRONT_BUFFER, (DWORD)made));
    d3d_release("front.target.release", made);
    for (i = 0; i < 3; i++) {
        static const DWORD pools[3] = {1, 2, 3};
        void *texture = NULL;
        d3d_words("front.texture", SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 1024, 1024, 1, 0, 21, pools[i], (DWORD)&texture), &pools[i], 1);
        SLOT(CALL2, texture, TEXTURE8_GET_SURFACE_LEVEL)(texture, 0, (DWORD)&made);
        line("front.texture.got", call1(DEVICE8_GET_FRONT_BUFFER, (DWORD)made));
        d3d_release("front.texture.release", made);
        d3d_release("front.texture.release", texture);
    }
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, watch, 0, 0, NULL, NULL, NULL, NULL, NULL, "d3d8cursor"};
    DWORD words[PRESENT8_WORDS];
    POINT at = {160, 120};
    void *d3d;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    first = LoadCursorA(NULL, (LPCSTR)32512);
    wc.instance = instance;
    wc.cursor = first;
    RegisterClassA(&wc);
    shown = CreateWindowExA(0, "d3d8cursor", "d3d8cursor", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    ShowWindow(shown, 5);
    take_last_input();
    line("front", (DWORD)SetForegroundWindow(shown));
    ClientToScreen(shown, &at);
    SetCursorPos(at.x, at.y);
    pump();
    d3d = Direct3DCreate8(220);
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)shown;
    words[7] = 1;
    line("device", SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)shown, 0x20, (DWORD)words, (DWORD)&dev));
    properties();
    turns();
    shades();
    failures();
    rest();
    front();
    put("d3d8cursor: end\r\n");
    ExitProcess(42);
}
