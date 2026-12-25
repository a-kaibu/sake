/*
 * クラスのアイコンの種類ごとの、ウィンドウを作る間の最後のエラーの縦断シナリオ (user32 の CreateWindowExA・RegisterClassExA・
 * SetClassLongA・DestroyIcon)。guest/iconerr.c は IDI_APPLICATION と資源のアイコンのクラスを、重なるウィンドウだけ先に測る。
 *
 * ここでは、標準の七つのアイコン (32512 から 32518)、資源のアイコン BOTH と LONE、CreateIcon のアイコン、CreateIcon で作って登録の後で
 * DestroyIcon したアイコン、壊した後で登録したアイコン、ハンドルでない値のクラスごとに、重なるウィンドウ (o) とポップアップ (p) を台本の順に
 * 作る。小さいアイコンを渡して登録したクラスと、SetClassLongA でアイコンを替えたクラスも測る。各呼び出しの前に最後のエラーを 1234 にし、
 * 各メッセージで手続きに入ったときと、呼び出しの後の最後のエラーを書く。始めにアイコンの無いクラスのウィンドウを作り、プロセスで最初の
 * 準備を済ませる。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    UINT size;
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HICON icon;
    HCURSOR cursor;
    HBRUSH background;
    LPCSTR menu_name;
    LPCSTR class_name;
    HICON icon_small;
} WNDCLASSEXA;

IMPORT unsigned short WINAPI RegisterClassExA(const WNDCLASSEXA *info);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HICON WINAPI CreateIcon(HINSTANCE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *mask, const BYTE *color);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT DWORD WINAPI SetClassLongA(HWND hwnd, int index, LONG value);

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

static HINSTANCE module;

static HWND make(const char *class_name, char kind) {
    HWND window;
    put(kind == 'o' ? " overlapped\r\n" : " popup\r\n");
    watch = TRUE;
    SetLastError(MARK);
    window = CreateWindowExA(0, class_name, "icon", kind == 'o' ? 0x02CA0000u : 0x80000000u, 0, 0, 656, 539, NULL, NULL, module, NULL);
    put_value("  window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    watch = FALSE;
    return window;
}

static void register_class(const char *class_name, HICON icon, HICON icon_small) {
    WNDCLASSEXA wc;
    DWORD made;
    wc.size = sizeof(wc);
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
    wc.icon_small = icon_small;
    SetLastError(MARK);
    made = RegisterClassExA(&wc) != 0;
    put(class_name);
    put_value(" class", made);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void break_icon(HICON icon) {
    DWORD done;
    SetLastError(MARK);
    done = (DWORD)DestroyIcon(icon);
    put_value(" destroy_icon", done);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void play(const char *class_name, const char *script) {
    int i;
    for (i = 0; script[i] != 0; i++) {
        DestroyWindow(make(class_name, script[i]));
    }
}

static HICON created(void) {
    return CreateIcon(module, 32, 32, 1, 1, bits, bits);
}

static void replace(const char *class_name, HICON first, HICON second) {
    HWND window;
    DWORD old;
    register_class(class_name, first, NULL);
    window = make(class_name, 'o');
    SetLastError(MARK);
    old = SetClassLongA(window, -14, (LONG)second);
    put_value(" replaced", old == (DWORD)first);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    old = SetClassLongA(window, -14, (LONG)second);
    put_value(" again", old == (DWORD)second);
    put_value(" error", GetLastError());
    put("\r\n");
    DestroyWindow(window);
    play(class_name, "op");
}

void entry(void) {
    static const char *const NAMES[] = {"Application", "Hand", "Question", "Exclamation", "Asterisk", "WinLogo", "Shield"};
    static const char *const POPUPS[] = {"PopApplication", "PopHand", "PopQuestion", "PopExclamation", "PopAsterisk", "PopWinLogo", "PopShield"};
    HICON application;
    HICON both;
    HICON lone;
    HICON icon;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconclass: start\r\n");
    module = GetModuleHandleA(NULL);
    register_class("None", NULL, NULL);
    play("None", "oop");
    for (i = 0; i < 7; i++) {
        icon = LoadIconA(NULL, (LPCSTR)(32512u + i));
        register_class(NAMES[i], icon, NULL);
        play(NAMES[i], "oop");
        register_class(POPUPS[i], icon, NULL);
        play(POPUPS[i], "ppo");
    }
    application = LoadIconA(NULL, (LPCSTR)32512);
    both = LoadIconA(module, "BOTH");
    lone = LoadIconA(module, "LONE");
    register_class("Both", both, NULL);
    play("Both", "oop");
    register_class("PopBoth", both, NULL);
    play("PopBoth", "ppo");
    register_class("Lone", lone, NULL);
    play("Lone", "oop");
    register_class("Created", created(), NULL);
    play("Created", "oop");
    register_class("PopCreated", created(), NULL);
    play("PopCreated", "ppo");
    icon = created();
    register_class("Broken", icon, NULL);
    break_icon(icon);
    break_icon(icon);
    play("Broken", "oop");
    break_icon(icon);
    icon = created();
    register_class("BrokenLater", icon, NULL);
    play("BrokenLater", "o");
    break_icon(icon);
    play("BrokenLater", "op");
    icon = created();
    break_icon(icon);
    register_class("Dead", icon, NULL);
    register_class("Junk", (HICON)0x1234, NULL);
    register_class("Small", application, both);
    play("Small", "op");
    register_class("SmallOnly", NULL, application);
    play("SmallOnly", "op");
    replace("ReplaceStock", NULL, application);
    replace("ReplaceResource", application, both);
    replace("ReplaceCreated", application, created());
    replace("ReplaceNone", application, NULL);
    put("iconclass: end\r\n");
    ExitProcess(42);
}
