/*
 * クラスの様式 CS_SAVEBITS (user32 の RegisterClassA)。体験版 206195984562 (WinRAR の自己解凍書庫) は説明の文を出す子の
 * クラス "RarHtmlClassName" を CS_SAVEBITS | CS_OWNDC | CS_DBLCLKS (0x828) で登録する。
 *
 * 様式ごと (無し、CS_SAVEBITS、0x828) に、登録の答え・GetClassInfoA の様式と追加のバイト・最後のエラーと、隠れたポップアップと
 * 題名の欄のあるウィンドウを作って壊す間のメッセージ・長方形を書く。様式が違っても出力の他の行は同じになる。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);

#define CS_DBLCLKS 0x0008u
#define CS_OWNDC 0x0020u
#define CS_SAVEBITS 0x0800u
#define WS_CAPTION 0x00C00000u
#define MARK 1234u

static LRESULT WINAPI window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT got;
    if (msg < 0xC000u) {
        put(" ");
        put_hex(msg);
    }
    got = DefWindowProcA(hwnd, msg, wparam, lparam);
    return got;
}

static void make(const char *label, const char *class_name, DWORD style) {
    RECT window, client;
    HWND hwnd;
    put(label);
    SetLastError(MARK);
    hwnd = CreateWindowExA(0, class_name, "savebits", style, 13, 17, 203, 101, NULL, NULL, GetModuleHandleA(NULL), NULL);
    put(" made=");
    put_hex((DWORD)(hwnd != NULL));
    put(" error=");
    put_hex(GetLastError());
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    put(" window=");
    put_hex((DWORD)(window.right - window.left));
    put(",");
    put_hex((DWORD)(window.bottom - window.top));
    put(" client=");
    put_hex((DWORD)client.right);
    put(",");
    put_hex((DWORD)client.bottom);
    SetLastError(MARK);
    put(" destroyed=");
    put_hex((DWORD)DestroyWindow(hwnd));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void one(const char *class_name, DWORD style) {
    WNDCLASSA wc, got;
    wc.style = style;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = class_name;
    put(class_name);
    SetLastError(MARK);
    put(" registered=");
    put_hex((DWORD)(RegisterClassA(&wc) != 0));
    put(" error=");
    put_hex(GetLastError());
    put(" info=");
    put_hex((DWORD)(GetClassInfoA(wc.instance, class_name, &got) != 0));
    put(" style=");
    put_hex(got.style);
    put(" extra=");
    put_hex((DWORD)got.window_extra);
    put("\r\n");
    make("popup", class_name, WS_POPUP);
    make("framed", class_name, WS_CAPTION);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("savebits: start\r\n");
    one("SakePlain", 0);
    one("SakeSaveBits", CS_SAVEBITS);
    one("SakeRarHtml", CS_SAVEBITS | CS_OWNDC | CS_DBLCLKS);
    put("savebits: end\r\n");
    ExitProcess(42);
}
