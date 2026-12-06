/*
 * 吉里吉里2 が乱数の種を集める関数の縦断シナリオ (ole32 の CoCreateGuid と user32 の EnumWindows)。
 *
 * - CoCreateGuid: 答え・最後のエラー・版 (4) と変種 (10xx) のビット・二度の値が違うこと・NULL の出力。
 * - EnumWindows: 自分の三つの最上位のウィンドウが呼び戻しに来る順 (Z 順。他のプロセスのウィンドウは数えない)、
 *   呼び戻しが FALSE を返したときの答えと最後のエラー、全て TRUE のときの答え。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    DWORD data1;
    unsigned short data2;
    unsigned short data3;
    unsigned char data4[8];
} GUID_VALUE;

typedef BOOL(CALLBACK *WNDENUMPROC)(HWND, LPARAM);

IMPORT long WINAPI CoCreateGuid(GUID_VALUE *guid);
IMPORT BOOL WINAPI EnumWindows(WNDENUMPROC proc, LPARAM data);

#define MARK 1234u
#define WS_POPUP 0x80000000u

static HWND windows[3];
static char order[8];
static DWORD seen;
static HWND stop_at;

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static BOOL CALLBACK visit(HWND hwnd, LPARAM data) {
    DWORD i;
    (void)data;
    for (i = 0; i < 3; i++) {
        if (windows[i] == hwnd && seen < 7) {
            order[seen] = (char)('a' + i);
            seen++;
        }
    }
    return hwnd != stop_at;
}

static void enumerate(const char *name, HWND stop) {
    BOOL answer;
    seen = 0;
    stop_at = stop;
    SetLastError(MARK);
    answer = EnumWindows(visit, 7);
    order[seen] = 0;
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    put(" order=");
    put(order);
    put("\r\n");
}

static void guid(const char *name, GUID_VALUE *value) {
    long answer;
    SetLastError(MARK);
    answer = CoCreateGuid(value);
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" version=");
    put_hex(value->data3 >> 12);
    put(" variant=");
    put_hex(value->data4[0] >> 6);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    GUID_VALUE first;
    GUID_VALUE second;
    long answer;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("krkrmisc: start\r\n");

    guid("guid.first", &first);
    guid("guid.second", &second);
    line("guid.differ", first.data1 != second.data1 || first.data2 != second.data2 || first.data3 != second.data3);
    SetLastError(MARK);
    answer = CoCreateGuid(NULL);
    line("guid.null", (DWORD)answer);
    line("guid.null.error", GetLastError());

    wc.style = 0;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "krkrmisc";
    RegisterClassA(&wc);
    for (i = 0; i < 3; i++) {
        windows[i] = CreateWindowExA(0, "krkrmisc", "w", WS_POPUP, 10, 10, 50, 50, NULL, NULL, GetModuleHandleA(NULL), NULL);
    }
    enumerate("enum.all", NULL);
    enumerate("enum.stop", windows[1]);
    for (i = 0; i < 3; i++) {
        DestroyWindow(windows[i]);
    }
    enumerate("enum.gone", NULL);
    put("krkrmisc: exit\r\n");
    ExitProcess(42);
}
