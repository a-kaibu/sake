/*
 * Direct3D 8 のマウスの印のゲストが分け合う部品: 前面に出した窓とその装置、今の印の見分け、印にする絵。
 */
#ifndef SAKE_D3D8CURSOR_H
#define SAKE_D3D8CURSOR_H

#include "d3d8dev.h"
#include "input.h"
#include "gdi.h"

IMPORT HCURSOR WINAPI GetCursor(void);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);

static HWND shown;
static HCURSOR first;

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

/* クラスと題が `name` の窓を前面に出し、マウスを窓の中へ置いて、320x240 の装置を作る。今の印は初めの矢印になる。 */
static void open_window(const char *name) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, name};
    DWORD words[PRESENT8_WORDS];
    POINT at = {160, 120};
    void *d3d;
    first = LoadCursorA(NULL, (LPCSTR)32512);
    wc.instance = instance;
    wc.cursor = first;
    RegisterClassA(&wc);
    shown = CreateWindowExA(0, name, name, 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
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
    /* 起動中の印から窓のクラスの印へは、マウスの動きが届いて初めて変わる。届く時刻によらず、同じ印から始める。 */
    SetCursor(first);
}

#endif
