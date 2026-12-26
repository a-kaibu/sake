/*
 * エージェントの試験のアプリ (`sake agent`): 文字・チェックボックス・入力欄・押しボタンを置いたウィンドウ。押されたボタンと
 * チェックボックスの印を標準出力へ書く。About は MessageBoxA を出し、OK で終わる。
 * ウィンドウの下には GDI で "Stage 1" を描き (押すと stage と書く)、描いてから塗りつぶす "Erased" も描く。
 * その下には裏の画面に描いた "Score 5" を BitBlt で写す。
 *
 * 人 (かエージェント) が押すのを待つので、Windows 実機の golden は持たない。
 */
#include "out.h"
#include "user.h"
#include "paint.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

IMPORT BOOL WINAPI IsDialogMessageA(HWND hwnd, MSG *msg);
IMPORT int WINAPI MessageBoxA(HWND owner, LPCSTR text, LPCSTR caption, UINT type);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, LPCSTR text, int count);
IMPORT HANDLE WINAPI CreateCompatibleBitmap(HDC dc, int cx, int cy);

#define CLASS_NAME "SakeAgentApp"
#define WM_CREATE_MESSAGE 0x0001u
#define WM_COMMAND 0x0111u
#define WM_PAINT 0x000Fu
#define WM_LBUTTONDOWN 0x0201u
#define BM_GETCHECK 0x00F0u
#define WM_SETFONT 0x0030u
#define ID_NEWS 100
#define ID_ABOUT 101
#define ID_NAME 102
#define WM_GETTEXT 0x000Du
#define ID_OK 1
#define PATCOPY_ROP 0x00F00021u
#define WHITENESS_ROP 0x00FF0062u
#define SRCCOPY_ROP 0x00CC0020u

static HANDLE font;

static void paint(HWND hwnd) {
    PAINTSTRUCT ps;
    HDC dc = BeginPaint(hwnd, &ps);
    HANDLE old = SelectObject(dc, font);
    TextOutA(dc, 30, 116, "Stage 1", 7);
    TextOutA(dc, 220, 116, "Erased", 6);
    PatBlt(dc, 220, 116, 60, 12, PATCOPY_ROP);
    SelectObject(dc, old);
    HDC back = CreateCompatibleDC(dc);
    HANDLE bitmap = CreateCompatibleBitmap(dc, 60, 12);
    HANDLE empty = SelectObject(back, bitmap);
    old = SelectObject(back, font);
    PatBlt(back, 0, 0, 60, 12, WHITENESS_ROP);
    TextOutA(back, 0, 0, "Score 5", 7);
    BitBlt(dc, 150, 116, 60, 12, back, 0, 0, SRCCOPY_ROP);
    SelectObject(back, old);
    SelectObject(back, empty);
    DeleteObject(bitmap);
    DeleteDC(back);
    EndPaint(hwnd, &ps);
}

static void build(HWND hwnd) {
    LOGFONTA face = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND label = CreateWindowExA(0, "STATIC", NULL, 0x50000000u, 20, 10, 260, 20, hwnd, NULL, instance, NULL);
    HWND news = CreateWindowExA(0, "BUTTON", NULL, 0x50010003u, 30, 40, 200, 20, hwnd, (HMENU)ID_NEWS, instance, NULL);
    HWND about = CreateWindowExA(0, "BUTTON", NULL, 0x50010000u, 30, 80, 100, 30, hwnd, (HMENU)ID_ABOUT, instance, NULL);
    HWND ok = CreateWindowExA(0, "BUTTON", NULL, 0x50010000u, 150, 80, 100, 30, hwnd, (HMENU)ID_OK, instance, NULL);
    HWND name = CreateWindowExA(0, "EDIT", NULL, 0x50010080u, 30, 62, 200, 16, hwnd, (HMENU)ID_NAME, instance, NULL);
    font = CreateFontIndirectA(&face);
    SendMessageA(name, WM_SETFONT, (WPARAM)font, 0);
    SendMessageA(label, WM_SETFONT, (WPARAM)font, 0);
    SendMessageA(news, WM_SETFONT, (WPARAM)font, 0);
    SendMessageA(about, WM_SETFONT, (WPARAM)font, 0);
    SendMessageA(ok, WM_SETFONT, (WPARAM)font, 0);
    SetFocus(news);
    SetWindowTextA(label, "Get news by mail.");
    SetWindowTextA(news, "&Send news");
    SetWindowTextA(about, "&About");
    SetWindowTextA(ok, "OK");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_CREATE_MESSAGE) {
        build(hwnd);
        return 0;
    }
    if (msg == WM_PAINT) {
        paint(hwnd);
        return 0;
    }
    if (msg == WM_LBUTTONDOWN) {
        put("stage\r\n");
        return 0;
    }
    if (msg == WM_COMMAND) {
        UINT id = wparam & 0xFFFFu;
        if (id == ID_NEWS) {
            put(SendMessageA(GetDlgItem(hwnd, ID_NEWS), BM_GETCHECK, 0, 0) != 0 ? "news on\r\n" : "news off\r\n");
        } else if (id == ID_ABOUT) {
            put("about\r\n");
            MessageBoxA(hwnd, "Agent test app", "About", 0);
            put("about closed\r\n");
        } else if (id == ID_OK) {
            char name[32];
            SendMessageA(GetDlgItem(hwnd, ID_NAME), WM_GETTEXT, sizeof name, (LPARAM)name);
            name[sizeof name - 1] = 0;
            put("name=");
            put(name);
            put("\r\nok\r\n");
            DestroyWindow(hwnd);
        }
        return 0;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        DeleteObject(font);
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND window;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.icon = NULL;
    wc.background = GetStockObject(5);
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    window = CreateWindowExA(8, CLASS_NAME, "Sign up", 0x00400000u, 40, 40, 300, 180, NULL, NULL, module, NULL);
    ShowWindow(window, 5);
    UpdateWindow(window);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        if (!IsDialogMessageA(window, &msg)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    }
    ExitProcess(42);
}
