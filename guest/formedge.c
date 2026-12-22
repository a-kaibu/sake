/*
 * 見えて前面の題名の欄のあるフォームの、枠の境の点での WindowFromPoint (手続きに尋ねるか) と WM_NCHITTEST の既定の答え。
 * アプリのウィンドウとフォームの作り方は guest/formmove.c と同じで、他のプロセスのウィンドウに覆われないようにフォームは最前面 (WS_EX_TOPMOST) に置く。点は、クライアントの左上から知った縁の幅と題名の欄の高さからの内と外の一画素で、枠の太さが変わっても同じ境を見る。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);

#define LEFT 0x90
#define TOP 0x80
#define WIDTH 0x140
#define HEIGHT 0xF0

static HWND form;
static int asked;

static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0084u) {
        asked = 1;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 尋ねたか (1 か 0) と、答えがこのウィンドウか。 */
static DWORD reach(int x, int y) {
    POINT point;
    HWND answer;
    point.x = LEFT + x;
    point.y = TOP + y;
    asked = 0;
    answer = WindowFromPoint(point);
    return (DWORD)asked | (answer == form ? 0x10u : 0u);
}

static DWORD default_hit(int x, int y) {
    return (DWORD)DefWindowProcA(form, 0x0084u, 0, (LPARAM)(((TOP + y) << 16) | (LEFT + x)));
}

#ifdef WHOLE_FRAME
/* 一行の、続く同じ答えの組 (始まりの x と答え)。 */
static void row(int y) {
    DWORD last = 0xFFFFFFFFu;
    int x;
    put_value("row", (DWORD)y);
    for (x = 0; x < WIDTH; x++) {
        DWORD now = reach(x, y) << 8 | default_hit(x, y);
        if (now != last) {
            put_value(" x", (DWORD)x);
            put_value(" got", now);
            last = now;
        }
    }
    put("\r\n");
}
#endif

static void ask(const char *name, int x, int y) {
    put(name);
    put_value(" reach", reach(x, y));
    put("\r\n");
}

static void hit(const char *name, int x, int y) {
    put(name);
    put_value(" hit", default_hit(x, y));
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc = {0, form_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeForm"};
    POINT inner = {0, 0};
    HWND app;
    int edge, caption;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("formedge: start\r\n");
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    wc.proc = DefWindowProcA;
    wc.class_name = "SakeApp";
    RegisterClassA(&wc);
    app = CreateWindowExA(0, "SakeApp", "app", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, wc.instance, NULL);
    form = CreateWindowExA(0x10008u, "SakeForm", "form", 0x06CA0000u, 0x60, 0x60, WIDTH, HEIGHT, app, NULL, wc.instance, NULL);
    SetWindowPos(app, NULL, 0, 0, 0, 0, 0x57);
    SetWindowPos(form, NULL, LEFT, TOP, WIDTH, HEIGHT, 0x14);
    ShowWindow(form, 1);
    ClientToScreen(form, &inner);
    edge = inner.x - LEFT;
    caption = inner.y - TOP;
    put_value("edge", (DWORD)edge);
    put_value(" caption", (DWORD)caption);
    put("\r\n");
#ifdef WHOLE_FRAME
    {
        int y;
        for (y = 0; y < caption + 3; y++) {
            row(y);
        }
        for (y = HEIGHT - edge - 3; y < HEIGHT; y++) {
            row(y);
        }
    }
#else
    ask("ask.top", WIDTH / 2, 0);
    ask("ask.caption.first", edge, edge);
    ask("ask.caption.last", WIDTH - edge - 1, caption - 1);
    ask("ask.below", 0, caption);
    ask("ask.client", edge, caption);
    ask("ask.bottom", WIDTH - 1, HEIGHT - 1);
    ask("ask.right", WIDTH, HEIGHT - 1);
    hit("hit.top", WIDTH - 1, 0);
    hit("hit.left", 0, caption);
    hit("hit.left.second", 1, caption);
    hit("hit.right", WIDTH - 1, caption);
    hit("hit.right.second", WIDTH - 2, caption);
    hit("hit.bottom", edge, HEIGHT - 1);
    hit("hit.bottom.second", edge, HEIGHT - 2);
    hit("hit.client", edge, caption);
    hit("hit.client.last", WIDTH - edge - 1, HEIGHT - edge - 1);
    hit("hit.outside", -1, 0);
#endif
    put("formedge: end\r\n");
    ExitProcess(42);
}
