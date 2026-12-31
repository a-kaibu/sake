/*
 * 隠れた親の下の子ウィンドウの拡張様式の書き換え (user32)。Notepad++ の編集欄は、主ウィンドウを見せる前に、子の編集欄に
 * WS_EX_CLIENTEDGE を足す。
 *
 * 呼ぶたびに、手続きの受けたメッセージ、戻り値、最後のエラー、様式と拡張様式、ウィンドウとクライアントの大きさを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define MARK 1234u
#define WS_CHILD 0x40000000u
#define WS_CLIPCHILDREN 0x02000000u
#define WS_HSCROLL 0x00100000u
#define WS_VSCROLL 0x00200000u

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINPOS;

typedef struct {
    RECT rects[3];
    const WINPOS *pos;
} CALC;

static HWND watched;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put(hwnd == watched ? "  child" : "  other");
        put_value(" msg", msg);
        if (msg == 0x7Cu || msg == 0x7Du) {
            const DWORD *styles = (const DWORD *)lparam;
            put_value(" which", (DWORD)wparam);
            put_value(" old", styles[0]);
            put_value(" new", styles[1]);
        } else if (msg == 0x83u) {
            const RECT *rect = (const RECT *)lparam;
            put_value(" w", (DWORD)wparam);
            put_value(" left", (DWORD)rect->left);
            put_value(" top", (DWORD)rect->top);
            put_value(" right", (DWORD)rect->right);
            put_value(" bottom", (DWORD)rect->bottom);
            if (wparam != 0) {
                put_value(" flags", ((const CALC *)lparam)->pos->flags);
                put_value(" after", (DWORD)(UINT_PTR)((const CALC *)lparam)->pos->after);
            }
        } else if (msg == 0x46u || msg == 0x47u) {
            const WINPOS *pos = (const WINPOS *)lparam;
            put_value(" flags", pos->flags);
            put_value(" after", (DWORD)(UINT_PTR)pos->after);
            put_value(" x", (DWORD)pos->x);
            put_value(" y", (DWORD)pos->y);
            put_value(" cx", (DWORD)pos->cx);
            put_value(" cy", (DWORD)pos->cy);
        } else if (msg == 0x05u || msg == 0x03u) {
            put_value(" w", (DWORD)wparam);
            put_value(" l", (DWORD)lparam);
        }
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void report(const char *name, DWORD got, DWORD error) {
    RECT rect = {0, 0, 0, 0};
    put_value(name, got);
    put_value(" error", error);
    put_value(" style", (DWORD)GetWindowLongA(watched, -16));
    put_value(" ex", (DWORD)GetWindowLongA(watched, -20));
    GetClientRect(watched, &rect);
    put_value(" width", (DWORD)rect.right);
    put_value(" height", (DWORD)rect.bottom);
    put("\r\n");
}

static void set_ex(const char *name, DWORD value) {
    DWORD got;
    DWORD error;
    put(name);
    put("\r\n");
    logging = 1;
    SetLastError(MARK);
    got = (DWORD)SetWindowLongA(watched, -20, (LONG)value);
    error = GetLastError();
    logging = 0;
    report("  old", got, error);
}

static void reframe(UINT flags) {
    DWORD got;
    DWORD error;
    put_value("reframe", flags);
    put("\r\n");
    logging = 1;
    SetLastError(MARK);
    got = (DWORD)SetWindowPos(watched, NULL, 0, 0, 0, 0, flags);
    error = GetLastError();
    logging = 0;
    report("  moved", got, error);
}

static void child(HINSTANCE module, HWND parent, const char *name, DWORD style, int show) {
    put(name);
    put("\r\n");
    watched = CreateWindowExA(0, "SakeExEdge", "", WS_CHILD | style, 0, 0, 200, 150, parent, NULL, module, NULL);
    if (show) {
        ShowWindow(watched, 5);
    }
    set_ex("client edge", 0x200u);
    reframe(0x37u);
    set_ex("same", 0x200u);
    set_ex("none", 0);
    reframe(0x37u);
    reframe(0x37u);
    reframe(0x27u);
    set_ex("client edge", 0x200u);
    reframe(0x27u);
    reframe(0x27u);
    set_ex("none", 0);
    reframe(0x27u);
}

/* スクロールバーの様式のある子。初めの呼び出しと、枠を変え直した後で、最後のエラーが違うかを見る。 */
static void barred(HINSTANCE module, HWND parent, const char *name, DWORD style, int show, int reframed) {
    put(name);
    put("\r\n");
    watched = CreateWindowExA(0, "SakeExEdge", "", WS_CHILD | style, 0, 0, 200, 150, parent, NULL, module, NULL);
    if (show) {
        ShowWindow(watched, 5);
    }
    if (reframed) {
        reframe(0x27u);
    }
    set_ex("client edge", 0x200u);
    set_ex("same", 0x200u);
    reframe(0x27u);
    set_ex("none", 0);
    set_ex("client edge", 0x200u);
    reframe(0x37u);
}

void entry(void) {
    HINSTANCE module = (HINSTANCE)GetModuleHandleA(NULL);
    WNDCLASSA class_ = {0};
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    class_.proc = proc;
    class_.instance = module;
    class_.class_name = "SakeExEdge";
    RegisterClassA(&class_);
    parent = CreateWindowExA(0, "SakeExEdge", "", 0x06CF0000u, 100, 100, 400, 300, NULL, NULL, module, NULL);
    child(module, parent, "shown child", WS_CLIPCHILDREN, 1);
    child(module, parent, "hidden child", 0, 0);
    barred(module, parent, "shown barred", WS_CLIPCHILDREN | WS_HSCROLL | WS_VSCROLL, 1, 0);
    barred(module, parent, "hidden barred", WS_CLIPCHILDREN | WS_HSCROLL | WS_VSCROLL, 0, 0);
    barred(module, parent, "vertical barred", WS_VSCROLL, 0, 0);
    barred(module, parent, "reframed barred", WS_HSCROLL | WS_VSCROLL, 0, 1);
    barred(module, parent, "second shown barred", WS_HSCROLL | WS_VSCROLL, 1, 0);
    barred(module, parent, "horizontal shown barred", WS_HSCROLL, 1, 0);
    ExitProcess(42);
}
