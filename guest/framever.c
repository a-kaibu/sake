/*
 * 枠の幅と、実行ファイルの求める Windows の版 (サブシステムの版) の関わり。guest/framever400.c が同じ中身を版 4.0 で作る。
 *
 * - metric: GetSystemMetrics の、枠・題名の欄・アイコン・最小の大きさの番号の値。
 * - adjust: 様式ごとの、メニューの有無と拡張の様式での AdjustWindowRectEx の広げた幅 (左・上・右・下)。
 * - window: 様式ごとの、300x200 の隠れたウィンドウのクライアントの大きさと左上の位置、WM_GETMINMAXINFO の既定の答え (送られなければ 0)。
 */
#include "out.h"
#include "user.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);

static DWORD track[10];

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (msg == 0x0024u) {
        int i;
        for (i = 0; i < 10; i++) {
            track[i] = ((const DWORD *)lparam)[i];
        }
    }
    return result;
}

static void field(DWORD value) {
    put(" ");
    put_hex(value);
}

void entry(void) {
    static const int metrics[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 21, 28, 29, 30, 31, 32, 33, 34, 35, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 71, 72, 83, 84, 92};
    static const DWORD styles[] = {
        0x80000000u, 0x80800000u, 0x80400000u, 0x80040000u, 0x80840000u, 0x80440000u, 0x80C00000u, 0x80C80000u, 0x80CA0000u, 0x80C40000u, 0x00000000u, 0x00CA0000u, 0x00CB0000u, 0x00CF0000u, 0x00040000u,
    };
    static const DWORD made[] = {0x80000000u, 0x80CA0000u, 0x00000000u, 0x00CA0000u, 0x00CB0000u, 0x00CF0000u};
    static const DWORD exes[] = {0u, 0x00000100u, 0x00000200u, 0x00040000u};
    WNDCLASSA wc;
    int i;
    int j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("framever: start\r\n");
    /* プロセスで最初の GetSystemMetrics の準備を、画面の幅で済ませる。 */
    GetSystemMetrics(0);
    for (i = 0; i < (int)(sizeof metrics / sizeof metrics[0]); i++) {
        put("metric");
        field((DWORD)metrics[i]);
        field((DWORD)GetSystemMetrics(metrics[i]));
        put("\r\n");
    }
    for (i = 0; i < (int)(sizeof styles / sizeof styles[0]); i++) {
        for (j = 0; j < 8; j++) {
            RECT rect = {0, 0, 0, 0};
            AdjustWindowRectEx(&rect, styles[i], j & 1, exes[j / 2]);
            put("adjust");
            field(styles[i]);
            field((DWORD)(j & 1));
            field(exes[j / 2]);
            field((DWORD)-rect.left);
            field((DWORD)-rect.top);
            field((DWORD)rect.right);
            field((DWORD)rect.bottom);
            put("\r\n");
        }
    }
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeFrameVersion";
    RegisterClassA(&wc);
    for (i = 0; i < (int)(sizeof made / sizeof made[0]); i++) {
        RECT rect = {0, 0, 0, 0};
        POINT at = {0, 0};
        HWND hwnd;
        for (j = 0; j < 10; j++) {
            track[j] = 0;
        }
        hwnd = CreateWindowExA(0, wc.class_name, "", made[i], 40, 50, 300, 200, NULL, NULL, wc.instance, NULL);
        GetClientRect(hwnd, &rect);
        ClientToScreen(hwnd, &at);
        put("window");
        field(made[i]);
        field((DWORD)rect.right);
        field((DWORD)rect.bottom);
        field((DWORD)(at.x - 40));
        field((DWORD)(at.y - 50));
        for (j = 2; j < 10; j++) {
            field(track[j]);
        }
        put("\r\n");
        DestroyWindow(hwnd);
    }
    put("framever: end\r\n");
    ExitProcess(42);
}
