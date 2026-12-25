/*
 * 一つの窓 (`window`) への呼び出しを書く部品 (guest/trialpop.h と guest/d3d8full.c が使う)。
 *
 * 手続きへ来るメッセージ (guest/showlog.h) と、それぞれの答えと最後のエラー (前に 1234 にする)、後のウィンドウとクライアントの
 * 長方形・様式・拡張様式と、画面の大きさを替えたならカーソルの位置を書く。showlog.h の印 (SHOWLOG_*) はこれより前に定める。
 */
#ifndef SAKE_GUEST_SHOWCALL_H
#define SAKE_GUEST_SHOWCALL_H

#include "out.h"
#include "user.h"
#include "showlog.h"

IMPORT BOOL WINAPI GetCursorPos(POINT *point);
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
IMPORT int WINAPI GetSystemMetrics(int index);

static HWND window;
/* 画面の大きさを替えたか (替える前のカーソルの位置は、動かした人による)。 */
static int switched;

static void call(const char *name) {
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
}

static void done(const char *name, DWORD result) {
    DWORD error = GetLastError();
    RECT got;
    POINT cursor;
    depth--;
    put_value(name, result);
    put_value(" error", error);
    put("\r\n");
    put(name);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    if (switched) {
        GetCursorPos(&cursor);
        put_value(" cursor", (DWORD)cursor.x);
        put(",");
        put_hex((DWORD)cursor.y);
    }
    put("\r\n");
}

static inline void pump(void) {
    MSG msg;
    int i;
    /* 取り出す間に最後のエラーが変わるかは問わない。 */
    SetLastError(0);
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.message != WM_COMPOSED && msg.hwnd == window && !MOUSE_VARIES(msg.message)) {
            put_value("peek", msg.message);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

#endif
