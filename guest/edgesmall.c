/*
 * WS_EX_CLIENTEDGE の枠に足りない大きさのウィンドウの、WM_NCCALCSIZE の既定の処理 (user32 の DefWindowProcA) の縦断シナリオ。
 *
 * 枠の種類 (子の WS_EX_CLIENTEDGE、題名の欄) ごとに、作った隠れたウィンドウへ幅と高さが 0 から 6 と 40 の長方形で WM_NCCALCSIZE を直に送り、答えの長方形を書く。
 * スクロールバーのある子には、バーの幅の 17 の前後の大きさを送る。
 */
#include "out.h"
#include "user.h"

static const int SIZES[] = {0, 1, 2, 3, 4, 5, 6, 40};
static const int BAR_SIZES[] = {0, 1, 16, 17, 18, 34, 40};

static void one(const char *name, HWND parent, DWORD style, DWORD ex_style, const int *sizes, int count) {
    int w, h;
    HWND window = CreateWindowExA(ex_style, "SakeEdge", NULL, style, 10, 20, 100, 90, parent, NULL, GetModuleHandleA(NULL), NULL);
    put(name);
    put(" made=");
    put_hex((DWORD)(window != NULL));
    put("\r\n");
    for (h = 0; h < count; h++) {
        for (w = 0; w < count; w++) {
            RECT rect;
            DWORD answer;
            rect.left = 100;
            rect.top = 200;
            rect.right = 100 + sizes[w];
            rect.bottom = 200 + sizes[h];
            answer = (DWORD)DefWindowProcA(window, 0x0083u, 0, (LPARAM)&rect);
            put(name);
            put(" ");
            put_hex((DWORD)sizes[w]);
            put(" ");
            put_hex((DWORD)sizes[h]);
            put(" answer=");
            put_hex(answer);
            put(" ");
            put_hex((DWORD)(rect.left - 100));
            put(",");
            put_hex((DWORD)(rect.top - 200));
            put(",");
            put_hex((DWORD)(rect.right - 100));
            put(",");
            put_hex((DWORD)(rect.bottom - 200));
            put("\r\n");
        }
    }
}

void entry(void) {
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("edgesmall: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeEdge";
    line("class", (DWORD)(RegisterClassA(&wc) != 0));
    parent = CreateWindowExA(0, "SakeEdge", NULL, 0x80000000u, 0, 0, 300, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    one("child.edge", parent, 0x40000000u, 0x200u, SIZES, 8);
    one("caption", NULL, 0x00CA0000u, 0, SIZES, 8);
    one("child.vbar", parent, 0x40200000u, 0, BAR_SIZES, 7);
    one("child.hbar", parent, 0x40100000u, 0, BAR_SIZES, 7);
    one("child.bars", parent, 0x40300000u, 0, BAR_SIZES, 7);
    one("child.edgebars", parent, 0x40300000u, 0x200u, BAR_SIZES, 7);
    put("edgesmall: end\r\n");
    ExitProcess(42);
}
