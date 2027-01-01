/*
 * 隠れた重なるウィンドウを SW_MAXIMIZE で見せるゲスト (user32)。
 *
 * ウィンドウは見せずに、持ち主にしたダイアログを閉じて活性にし、フォーカスを外してから見せる (Castle of the Winds の起動の順)。呼び出しの間に届くメッセージ (guest/winlog.h) と、前後のウィンドウと
 * クライアントの長方形、スタイル、IsZoomed、画面と作業の領域の大きさを書く。同じ実行ファイルを Windows 実機と sake で動かし、
 * 標準出力と終了コードを比べる。
 */
#include "winlog.h"

/* キーボードの INPUT (i686 の 28 バイト)。 */
typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef unsigned short WORD;

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT UINT_PTR WINAPI SetTimer(HWND hwnd, UINT_PTR id, UINT elapse, TIMERPROC proc);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI IsZoomed(HWND hwnd);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *out, UINT flags);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

/* 持ち主つきの DS_SETFONT・DS_MODALFRAME の箱 (WS_POPUP・WS_CAPTION・WS_SYSMENU) に、押しボタン一つ。 */
static __declspec(align(4)) WORD built[64];

/* 項目の前を 4 バイトの境界にそろえる。 */
static void build(void) {
    static const WORD head[] = {0x00c0, 0x80c8, 0, 0, 1, 10, 10, 120, 60, 0, 0, 'B', 'o', 'x', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0};
    static const WORD item[] = {0x0001, 0x5001, 0, 0, 40, 30, 40, 14, 1, 0xffff, 0x0080, 'O', 'K', 0, 0};
    int at = 0, i;
    for (i = 0; i < (int)(sizeof head / sizeof head[0]); i++) {
        built[at++] = head[i];
    }
    if (at & 1) {
        built[at++] = 0;
    }
    for (i = 0; i < (int)(sizeof item / sizeof item[0]); i++) {
        built[at++] = item[i];
    }
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    (void)lparam;
    if (msg == 0x0110u) {
        SetTimer(hwnd, 1, 200, NULL);
        return TRUE;
    }
    if (msg == 0x0113u) {
        EndDialog(hwnd, 7);
        return TRUE;
    }
    return FALSE;
}

static void state(const char *when, HWND hwnd) {
    RECT window;
    RECT client;
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    put(when);
    put_screen_rect(" window", &window);
    put_rect(" client", &client);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put_value(" zoomed", (DWORD)IsZoomed(hwnd));
    put_window(" focus", GetFocus());
    put_window(" active", GetActiveWindow());
    put("\r\n");
}

#ifdef AFTER_MAXIMIZE
static void AFTER_MAXIMIZE(HWND window, HINSTANCE module);
#endif

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HMENU bar;
    HWND window;
    RECT work;
    BOOL was;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("showmax: start\r\n");
    put_value("screen", (DWORD)GetSystemMetrics(0));
    put_value(",", (DWORD)GetSystemMetrics(1));
    put_value(" maximized", (DWORD)GetSystemMetrics(61));
    put_value(",", (DWORD)GetSystemMetrics(62));
    SystemParametersInfoA(48, 0, &work, 0);
    put_rect(" work", &work);
    put("\r\n");
    wc.proc = naming_proc;
    wc.instance = module;
    wc.background = (HBRUSH)6;
    wc.class_name = "SakeShowMax";
    RegisterClassA(&wc);
    bar = CreateMenu();
    AppendMenuA(bar, 0, 100u, "&File");
    build();
    take_last_input();
    name_next(0, "parent");
    window = CreateWindowExA(0, "SakeShowMax", "SakeShowMax", 0x00CF0000u, 40, 40, 320, 240, NULL, bar, module, NULL);
    DialogBoxIndirectParamA(module, built, window, dialog_proc, 0);
    SetFocus(NULL);
    drain();
    state("hidden", window);
    on_screen = 1;
    logging = 1;
    call_begin("maximize");
    was = ShowWindow(window, 3);
    call_end("maximize", (DWORD)was);
    logging = 0;
    state("shown", window);
    logging = 1;
    drain();
    logging = 0;
#ifdef AFTER_MAXIMIZE
    AFTER_MAXIMIZE(window, module);
#endif
    put("showmax: end\r\n");
    ExitProcess(42);
}
