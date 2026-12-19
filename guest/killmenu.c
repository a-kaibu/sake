/*
 * メニューの項目を消す縦断シナリオ (user32 の DeleteMenu の MF_BYPOSITION と MF_BYCOMMAND、消した後の DrawMenuBar)。
 * NScripter の体験版はスクリプトの命令で、ウィンドウのメニューの最上段のポップアップを位置で消し (7 と 2)、
 * DrawMenuBar を呼ぶ。
 *
 * 資源は guest/killmenu.rc (体験版の IDR_MENU と同じ形の表)。NScripter と同じ様式のメニューつきの隠れたウィンドウを
 * 作り、
 * - 位置で消す: ポップアップ (7、続けて 2)、コマンドの項目、範囲の外、負の位置。消したポップアップのサブメニュー
 *   (入れ子も) がまだ生きているか。
 * - 番号で消す: ポップアップの中の項目、無い番号。無いハンドル。
 * - それぞれの答え・最後のエラー・項目の数・その間に手続きへ来たメッセージの数。
 * - 消した後の DrawMenuBar の答え・最後のエラー・WM_UAHMEASUREMENUITEM の数・その間のメッセージ (番号、登録した
 *   ものは 0xC000、WM_GETICON は wParam も、WM_UAHINITMENU は UAHMENU の旗も) と、残った最上段の項目の長方形。続けてもう一度、ポップアップの中の項目だけを
 *   消した後、最上段のコマンドの項目を消した後、消せなかった後の DrawMenuBar。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI DeleteMenu(HMENU menu, UINT position, UINT flags);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define MF_BYCOMMAND 0x0000u
#define MF_BYPOSITION 0x0400u

static DWORD messages;
static DWORD measures;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void count_line(const char *name, HMENU menu) {
    SetLastError(MARK);
    put(name);
    put_value(".count", (DWORD)GetMenuItemCount(menu));
    put_value(" error", GetLastError());
    put("\r\n");
}

static void del(const char *name, HMENU menu, UINT item, UINT flags) {
    BOOL done;
    messages = 0;
    SetLastError(MARK);
    done = DeleteMenu(menu, item, flags);
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put_value(" messages", messages);
    put("\r\n");
}

static int tracing;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    messages++;
    if (tracing) {
        put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
        put_value(" wparam", msg == 0x007Fu ? wparam : 0u);
        if (msg == 0x0093u) {
            put_value(" flags", ((const DWORD *)lparam)[2]);
        }
        put("\r\n");
    }
    if (msg == 0x0094u) {
        measures++;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void draw(const char *name, HWND window) {
    BOOL done;
    messages = 0;
    measures = 0;
    put(name);
    put(".call\r\n");
    tracing = 1;
    SetLastError(MARK);
    done = DrawMenuBar(window);
    tracing = 0;
    put_value(name, (DWORD)done);
    put_value(" error", GetLastError());
    put_value(" messages", messages);
    put_value(" measures", measures);
    put("\r\n");
}

/* 行の全ての項目の長方形 (GetMenuItemRect) と、その最後のエラー・間に手続きへ来たメッセージ。失敗した項目は 0 の長方形を書く。 */
static void rects(const char *name, HWND window, HMENU menu) {
    int count;
    int i;
    count = GetMenuItemCount(menu);
    for (i = 0; i < count; i++) {
        RECT rect;
        rect.left = 0;
        rect.top = 0;
        rect.right = 0;
        rect.bottom = 0;
        BOOL done;
        messages = 0;
        put(name);
        put_value(".item", (DWORD)i);
        put("\r\n");
        tracing = 1;
        SetLastError(MARK);
        done = GetMenuItemRect(window, menu, (UINT)i, &rect);
        tracing = 0;
        put_value("  ok", (DWORD)done);
        put_value(" error", GetLastError());
        put_value(" messages", messages);
        put_value(" rect", (DWORD)rect.left);
        put(",");
        put_hex((DWORD)rect.top);
        put(",");
        put_hex((DWORD)rect.right);
        put(",");
        put_hex((DWORD)rect.bottom);
        put("\r\n");
    }
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    HMENU menu;
    HMENU popup7;
    HMENU nested;
    HMENU popup2;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("killmenu: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeKillMenu";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    menu = LoadMenuA(module, "IDR_MENU");
    popup7 = GetSubMenu(menu, 7);
    nested = GetSubMenu(popup7, 1);
    popup2 = GetSubMenu(menu, 2);
    window = CreateWindowExA(0, "SakeKillMenu", "menu", WS_NSCRIPTER, 0, 0, 656, 539, NULL, menu, module, NULL);
    put_value("window", window != NULL);
    put("\r\n");

    del("pos.popup7", menu, 7, MF_BYPOSITION);
    count_line("pos.popup7.menu", menu);
    count_line("pos.popup7.sub", popup7);
    count_line("pos.popup7.nested", nested);
    del("pos.popup2", menu, 2, MF_BYPOSITION);
    count_line("pos.popup2.menu", menu);
    count_line("pos.popup2.sub", popup2);
    del("pos.command", menu, 4, MF_BYPOSITION);
    count_line("pos.command.menu", menu);
    del("pos.out", menu, 20, MF_BYPOSITION);
    del("pos.negative", menu, (UINT)-1, MF_BYPOSITION);
    count_line("pos.out.menu", menu);
    del("command.nested", menu, 40015, MF_BYCOMMAND);
    SetLastError(MARK);
    put_value("command.nested.state", GetMenuState(menu, 40015, MF_BYCOMMAND));
    put_value(" error", GetLastError());
    put("\r\n");
    count_line("command.nested.sub", GetSubMenu(menu, 2));
    del("command.missing", menu, 12345, MF_BYCOMMAND);
    del("bad", (HMENU)0x1234, 0, MF_BYPOSITION);

    draw("draw", window);
    rects("rect", window, menu);
    draw("draw.again", window);
    del("nested.only", menu, 40014, MF_BYCOMMAND);
    draw("draw.nested", window);
    del("top.command", menu, 3, MF_BYPOSITION);
    draw("draw.top", window);
    del("top.missing", menu, 30, MF_BYPOSITION);
    draw("draw.missing", window);
    /* 並べた後に位置で消すと、並べ直すまで長方形を答えない (並べた長方形を忘れる)。 */
    rects("laid", window, menu);
    del("laid.delete", menu, 0, MF_BYPOSITION);
    rects("unlaid", window, menu);
    draw("draw.relaid", window);
    rects("relaid", window, menu);
    DestroyWindow(window);
    put("killmenu: end\r\n");
    ExitProcess(42);
}
