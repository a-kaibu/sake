/*
 * アイコンの種類ごとの、クラスのアイコンのあるウィンドウを作る間の最後のエラーの縦断シナリオ (user32 の CreateWindowExA)。
 * guest/iconerr.c は IDI_APPLICATION と資源のアイコンのクラスを測る。ここでは、標準の七つのアイコン (32512 から 32518) と CreateIcon の
 * アイコン、CreateIcon で作って登録の後で壊したアイコンのクラスの、重なるウィンドウを二つとポップアップを一つ作る。各 CreateWindowExA の
 * 前に最後のエラーを 1234 にし、各メッセージで手続きに入ったときと、作った後の最後のエラーを書く。始めにアイコンの無いクラスの
 * ウィンドウを作り、プロセスで最初の準備を済ませる。
 */
#include "out.h"
#include "gdi.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HICON WINAPI CreateIcon(HINSTANCE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *mask, const BYTE *color);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);

#define MARK 1234u

static BYTE bits[128];
static BOOL watch;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD entered = GetLastError();
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (watch) {
        put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
        put_value(" entered", entered);
        put_value(" left", GetLastError());
        put("\r\n");
    }
    return result;
}

static void create(const char *class_name, HINSTANCE module, DWORD style) {
    HWND window;
    put_value(" style", style);
    put("\r\n");
    watch = TRUE;
    SetLastError(MARK);
    window = CreateWindowExA(0, class_name, "icon", style, 0, 0, 656, 539, NULL, NULL, module, NULL);
    put_value(" window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    watch = FALSE;
    DestroyWindow(window);
}

static void play(const char *class_name, HINSTANCE module, HICON icon, BOOL broken) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = icon;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = class_name;
    SetLastError(MARK);
    put(class_name);
    put_value(" class", RegisterClassA(&wc) != 0);
    put_value(" error", GetLastError());
    if (broken) {
        put_value(" destroyed", (DWORD)DestroyIcon(icon));
    }
    put("\r\n");
    create(class_name, module, 0x02CA0000u);
    create(class_name, module, 0x02CA0000u);
    create(class_name, module, 0x80000000u);
}

void entry(void) {
    static const char *const NAMES[] = {"Application", "Hand", "Question", "Exclamation", "Asterisk", "WinLogo", "Shield"};
    HINSTANCE module;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconclass: start\r\n");
    module = GetModuleHandleA(NULL);
    play("None", module, NULL, FALSE);
    for (i = 0; i < 7; i++) {
        play(NAMES[i], module, LoadIconA(NULL, (LPCSTR)(32512u + i)), FALSE);
    }
    play("Created", module, CreateIcon(module, 32, 32, 1, 1, bits, bits), FALSE);
    play("Broken", module, CreateIcon(module, 32, 32, 1, 1, bits, bits), TRUE);
    put("iconclass: end\r\n");
    ExitProcess(42);
}
