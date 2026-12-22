/*
 * 持ち主つきの枠の無いポップアップを隠れたまま作る縦断シナリオ (user32 の CreateWindowExA・GetWindow・GetParent・SetWindowPos・IsIconic・
 * DestroyWindow)。古い体験版 (113f) は、様式 0x02CF0000 の隠れた重なるウィンドウを持ち主にして、クラス yIMncl
 * (様式 0x1003、背景なし) のポップアップ (様式 WS_POPUP、位置 (0, 0)、大きさ 1920x20) を作り、SetWindowPos(HWND_TOP, 0, 0, 0, 0,
 * 0x233) を呼ぶ。
 *
 * 作る間・置く間・壊す間に両方の手続きに届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。一つ目のポップアップは自分で壊し、
 * 二つ目のポップアップは持ち主を壊して一緒に壊す。名前が空の文字列の
 * クラスの登録 (RegisterClassA・RegisterClassExA) も問う。
 */
#include "winlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI IsIconic(HWND hwnd);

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
    HICON small_icon;
} WNDCLASSEXA;

IMPORT ATOM WINAPI RegisterClassExA(const WNDCLASSEXA *wc);

#define WS_OWNER 0x02CF0000u
#define BLACK_BRUSH 4

static HINSTANCE module;

static HWND owned(HWND owner, int slot, const char *name) {
    HWND window;
    call_begin("create");
    name_next(slot, name);
    window = CreateWindowExA(0, "yIMncl", "yIMncl", WS_POPUP, 0, 0, 1920, 20, owner, NULL, module, NULL);
    call_end("create", window != NULL);
    return window;
}

static void iconic(const char *name, HWND window) {
    call_begin(name);
    call_end(name, (DWORD)IsIconic(window));
}

void entry(void) {
    WNDCLASSA wc;
    WNDCLASSEXA ex;
    HWND owner;
    HWND popup;
    HWND second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ownedpop: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeOwner";
    put_value("class.owner", RegisterClassA(&wc) != 0);
    put("\r\n");
    wc.style = 0x1003;
    wc.background = NULL;
    wc.class_name = "";
    call_begin("class.empty");
    call_end("class.empty", RegisterClassA(&wc) != 0);
    ex.size = sizeof ex;
    ex.style = wc.style;
    ex.proc = wc.proc;
    ex.class_extra = 0;
    ex.window_extra = 0;
    ex.instance = module;
    ex.icon = wc.icon;
    ex.cursor = wc.cursor;
    ex.background = NULL;
    ex.menu_name = NULL;
    ex.class_name = "";
    ex.small_icon = NULL;
    call_begin("classex.empty");
    call_end("classex.empty", RegisterClassExA(&ex) != 0);
    ex.class_name = "yIMncl";
    call_begin("classex.popup");
    call_end("classex.popup", RegisterClassExA(&ex) != 0);

    owner = CreateWindowExA(0, "SakeOwner", "SakeOwner", WS_OWNER, -448, -180, 640, 480, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    logging = 1;
    popup = owned(owner, 1, "popup");
    put_family("popup", popup);
    put_family("owner", owner);
    iconic("iconic.popup", popup);
    iconic("iconic.owner", owner);
    iconic("iconic.null", NULL);
    call_begin("pos.top");
    call_end("pos.top", (DWORD)SetWindowPos(popup, NULL, 0, 0, 0, 0, 0x233u));
    put_family("popup", popup);
    second = owned(owner, 2, "second");
    put_family("second", second);
    put_family("popup", popup);
    drain();

    call_begin("destroy.popup");
    call_end("destroy.popup", (DWORD)DestroyWindow(popup));
    put_value("alive popup", (DWORD)IsWindow(popup));
    put_value(" second", (DWORD)IsWindow(second));
    put_value(" owner", (DWORD)IsWindow(owner));
    put("\r\n");
    iconic("iconic.destroyed", popup);
    call_begin("destroy.owner");
    call_end("destroy.owner", (DWORD)DestroyWindow(owner));
    put_value("alive second", (DWORD)IsWindow(second));
    put_value(" owner", (DWORD)IsWindow(owner));
    put("\r\n");
    drain();
    put("ownedpop: end\r\n");
    ExitProcess(42);
}
