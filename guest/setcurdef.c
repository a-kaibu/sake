/*
 * クラスのカーソルのあるウィンドウとないウィンドウの、WM_SETCURSOR の既定の処理の縦断シナリオ。体験版 b502b06fe9f1 (QLIE、Delphi
 * の Forms) のフォームは、マウスの下に見せられると DefWindowProcA へ WM_SETCURSOR を渡す。
 *
 * 当たりの番号 (lParam の下位) ごとに、今のカーソルを手 (IDC_HAND) にしてから DefWindowProcA を呼び、答え・後の今のカーソルの
 * 名前・最後のエラー (前に 1234 にする)・手続きに届いたメッセージを書く。隠れたフォーム、クラスのカーソルのないアプリの
 * ウィンドウ、枠の無いポップアップ、大きさを変える枠のあるウィンドウ、尋ねるウィンドウが NULL のとき、見えるフォームの順。
 */
#include "winlog.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI GetCursor(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define KINDS 16

static const DWORD kinds[KINDS] = {32512, 32513, 32514, 32515, 32516, 32642, 32643, 32644, 32645, 32646, 32648, 32649, 32650, 32651, 32640, 32641};
static HCURSOR cursors[KINDS];

static void put_cursor(HCURSOR cursor) {
    int i;
    put(" cursor=");
    if (cursor == NULL) {
        put("0");
        return;
    }
    for (i = 0; i < KINDS; i++) {
        if (cursors[i] == cursor) {
            put_hex(kinds[i]);
            return;
        }
    }
    put("other");
}

static void ask(const char *name, HWND hwnd, HWND over, int hit, UINT mouse) {
    LRESULT result;
    DWORD error;
    HCURSOR after;
    SetCursor(cursors[11]);
    SetLastError(MARK);
    result = DefWindowProcA(hwnd, WM_SETCURSOR, (WPARAM)over, (LPARAM)(((DWORD)mouse << 16) | ((DWORD)hit & 0xFFFFu)));
    error = GetLastError();
    after = GetCursor();
    put(name);
    put_value(" hit", (DWORD)hit & 0xFFFFu);
    put_value(" mouse", mouse);
    put_value(" result", (DWORD)result);
    put_cursor(after);
    put_value(" error", error);
    put("\r\n");
}

static void all(const char *name, HWND hwnd) {
    int hit;
    for (hit = -2; hit <= 23; hit++) {
        ask(name, hwnd, hwnd, hit, 0x0200u);
    }
    ask(name, hwnd, hwnd, 1, 0x0201u);
    ask(name, hwnd, hwnd, 1, 0);
    ask(name, hwnd, hwnd, 2, 0x00A1u);
    ask(name, hwnd, hwnd, 2, 0);
}

static HWND make(const char *name, int slot, DWORD ex, DWORD style, HWND parent) {
    HWND hwnd = CreateWindowExA(ex, "SakeForm", name, style, 0x90, 0x80, 0x140, 0xF0, parent, NULL, GetModuleHandleA(NULL), NULL);
    watch(slot, hwnd, name);
    return hwnd;
}

void entry(void) {
    WNDCLASSA wc = {0, naming_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeApp"};
    HWND app;
    HWND form;
    HWND plain;
    HWND thick;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("setcurdef: start\r\n");
    for (i = 0; i < KINDS; i++) {
        cursors[i] = LoadCursorA(NULL, (LPCSTR)kinds[i]);
    }
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    wc.style = 8;
    wc.cursor = cursors[3];
    wc.class_name = "SakeForm";
    RegisterClassA(&wc);
    app = CreateWindowExA(0, "SakeApp", "app", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, wc.instance, NULL);
    watch(0, app, "app");
    form = make("form", 1, 0x10000u, 0x06CA0000u, app);
    plain = make("plain", 2, 0, 0x80000000u, NULL);
    thick = make("thick", 3, 0, 0x00CF0000u, NULL);
    on_screen = 1;
    logging = 1;
    all("form", form);
    all("app", app);
    all("plain", plain);
    all("thick", thick);
    ask("zero", form, NULL, 1, 0x0200u);
    ask("zero", form, NULL, 2, 0x0200u);
    logging = 0;
    SetWindowPos(app, NULL, 0, 0, 0, 0, 0x57);
    SetWindowPos(form, NULL, 0xA0, 0x90, 0x140, 0xF0, 0x14);
    ShowWindow(form, 1);
    logging = 1;
    all("shown", form);
    put("setcurdef: exit\r\n");
    ExitProcess(42);
}
