/*
 * 隠れたダイアログの WM_INITDIALOG の中で、ゲストのクラスの子ウィンドウを作って見せる縦断シナリオ (user32 の DialogBoxParamA・CreateWindowExA・
 * ShowWindow・UpdateWindow・DestroyWindow)。古い体験版 (2061 の WinRAR の自己解凍書庫) は、使用許諾のダイアログに、様式 0x828 のクラスの子
 * ウィンドウ (様式 WS_CHILD、題名 NULL、作成の引数つき) を作り、ShowWindow(SW_SHOW) と UpdateWindow を呼ぶ。
 *
 * 作る間・見せる間・壊す間にダイアログと子の手続きに届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。ダイアログは
 * 見せずに WM_INITDIALOG の中で閉じる。書体は guest/sakedlg.h の試験の書体。ダイアログの置き場は画面の
 * 大きさで変わるので、長方形はダイアログのクライアントの左上からの位置で書く。
 */
#include "winlog.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);

#define WM_INITDIALOG 0x0110u
#define SW_SHOW 5

static HINSTANCE module;

static HWND child(HWND parent, int slot, const char *name) {
    HWND window;
    call_begin("create");
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeLicense", NULL, 0x40000000u, 20, 30, 200, 100, parent, NULL, module, (LPVOID)0x77);
    call_end("create", window != NULL);
    return window;
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_INITDIALOG) {
        HWND first;
        HWND second;
        watch(0, hwnd, "dialog");
        ClientToScreen(hwnd, &origin);
        logging = 1;
        first = child(hwnd, 1, "first");
        put_family("first", first);
        call_begin("show");
        call_end("show", (DWORD)ShowWindow(first, SW_SHOW));
        put_family("first", first);
        call_begin("update");
        call_end("update", (DWORD)UpdateWindow(first));
        call_begin("show.again");
        call_end("show.again", (DWORD)ShowWindow(first, SW_SHOW));
        call_begin("destroy.first");
        call_end("destroy.first", (DWORD)DestroyWindow(first));
        second = child(hwnd, 2, "second");
        call_begin("show");
        call_end("show", (DWORD)ShowWindow(second, SW_SHOW));
        call_begin("end");
        call_end("end", (DWORD)EndDialog(hwnd, 5));
        return TRUE;
    }
    if (!unlogged(msg, lparam)) {
        enter(hwnd, msg, wparam, lparam);
        leave(hwnd, msg, lparam, 0);
    }
    return FALSE;
}

void entry(void) {
    WNDCLASSA wc;
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childdlg: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    put("\r\n");
    wc.style = 0x828;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeLicense";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    put_value("result", (DWORD)DialogBoxParamA(module, "CHILDWNDDLG", NULL, dialog_proc, 0));
    put("\r\n");
    put("childdlg: end\r\n");
    ExitProcess(42);
}
