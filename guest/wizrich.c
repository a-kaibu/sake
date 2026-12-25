/*
 * 見える文章の欄の縦断シナリオ。体験版 c02c の Inno Setup は、次のページに RichEdit20A を元にした読むだけの欄を置き、日本語の文書を流し込んで
 * からページを見せ、欄へ SetFocus する。Tab で「戻る」、「次へ」とフォーカスを移すとき、VCL は WM_SETFOCUS の中で、前のボタンの既定の枠を
 * 外して新しいボタンに付ける (BM_SETSTYLE)。描き終えた画素は、点滅する挿入点の無い、フォーカスの移った後に書く。
 * 資源は guest/wizrich.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizrich"
#define WIZARD_PARTS_ONLY
#define WATCHED 13
#include "wizpaint.h"
#include "lastkey.h"
#define state rich_state
#include "richtext.h"
#undef state

IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI GetCaretPos(POINT *point);
#define BM_SETSTYLE 0x00F4u
#define WM_GETDLGCODE 0x0087u
#define WM_NCHITTEST 0x0084u
#define WM_CHANGEUISTATE 0x0127u
#define WM_KEYUP 0x0101u

/* 932 の文書。長い段落・一つだけの LF・URL・全角の英字を含む。 */
static const char DOCUMENT[] =
    "\x81u\x8c\xa9\x96{\x82\xc6\x8e\xca\x82\xb5\x82\xcc\x8eg\x97p\x8b\x96\x91\xf8\x81`\x8c\xa9\x96{\x82\xcd\x92N\x82\xc9\x82\xc5\x82\xe0\x93n\x82\xb9\x82\xe9\x81` "
    "\x8e\x8e\x97p\x94\xc5\x81v\x82\xc5\x82\xb7\x81""B\r\n"
    "\x82\xb1\x82\xcc\x83Q\x83X\x83g\x82\xcc\x82v\x89\xe6\x96\xca\x82\xf0\x82\xd0\x82\xc6\x82\xc2\x82\xbe\x82\xaf\x93\xc7\x82\xde\x82\xb1\x82\xc6\x82\xaa\x82\xc5\x82\xab\x82\xdc\x82\xb7"
    "\x81""B\r\n"
    "\r\n"
    "\x81\xa6\x92\x8d\x88\xd3\x93_\r\n"
    "\x96{\x8c\xa9\x96{\x82\xcd DirectX9.2 \x82\xf0\x8eQ\x8dl\x82\xc9\x82\xb5\x82\xc4\x82\xa8\x82\xe8"
    "\x82\xdc\x82\xb7\x81""B\r\n"
    "\x82\xb1\x82\xcc\x83""C\x83\x93\x83X\x83g\x81[\x83\x89\x81[\x82\xc5\x82\xcd DirectX \x82\xcd\x83Z\x83""b\x83g"
    "\x83""A\x83""b\x83v\x82\xb3\x82\xea\x82\xdc\x82\xb9\x82\xf1\x82\xcc\x82\xc5\x81""A\x82\xa8\x8eg\x82\xa2\x82\xcc\x8a\xc2\x8b\xab\x82\xf0\x8am\x82\xa9\x82\xdf\x82\xc4\x82\xa2\x82\xbd"
    "\x82\xbe\x82\xab\x81""A\x91\xab\x82\xe8\x82\xc8\x82\xa2\x8f\xea\x8d\x87\x82\xcd\x95\xca\x82\xc9\x83""C\x83\x93\x83X\x83g\x81[\x83\x8b\x82\xb5\x82\xc4\x82\xa2\x82\xbd\x82\xbe\x82\xab"
    "\x82\xdc\x82\xb7\x82\xe6\x82\xa4\x82\xa8\x8a\xe8\x82\xa2\x82\xa2\x82\xbd\x82\xb5\x82\xdc\x82\xb7\x81""B\r\n"
    "\r\n"
    "\x81u\x8c\xa9\x96{\x82\xc6\x8e\xca\x82\xb5\x82\xcc\x8eg\x97p\x8b\x96\x91\xf8\x81`\x8c\xa9\x96{\x82\xcd\x92N\x82\xc9\x82\xc5\x82\xe0\x93n\x82\xb9\x82\xe9\x81`\x81v"
    " \x82\xcd SAKE \x82\xcc\x92\x98\x8d\xec\x95\xa8\x82\xc5\x82\xb7\x81""B\r\n"
    "Copyright (C) 2026 SAKE "
    "All rights reserved.\r\n"
    "\r\n"
    "\x96{\x8c\xa9\x96{\x82\xcd OggSample \x82\xf0\x8eg\x97p\x82\xb5\x82\xc4\x82\xa8\x82\xe8\x82\xdc\x82\xb9"
    "\x82\xf1\x81""B\r\n"
    "THE OggSample SOURCE COD"
    "E IS (C) COPYRIGHT 1994-"
    "2007\n"
    "by the Example.org Found"
    "ation, http://www.exampl"
    "e.org/\n";

static HWND back;
static HWND standard;

/* VCL のボタン: フォーカスを得ると、既定の枠を前のボタンから移してから、元の手続きに渡す。 */
static LRESULT CALLBACK button_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_SETFOCUS && standard != hwnd) {
        HWND before = standard;
        standard = hwnd;
        SetLastError(MARK);
        SendMessageA(before, BM_SETSTYLE, 0, 1);
        SetLastError(MARK);
        SendMessageA(hwnd, BM_SETSTYLE, 1, 1);
    }
    return derived_proc(hwnd, msg, wparam, lparam);
}

static void inherit(const char *base, const char *derived, WNDPROC proc, int first, int last) {
    WNDCLASSA info;
    int i;
    GetClassInfoA(module, base, &info);
    for (i = first; i <= last; i++) {
        inherited[i] = info.proc;
    }
    info.style = 0xB;
    info.proc = proc;
    info.instance = module;
    info.class_name = derived;
    put_value(derived, RegisterClassA(&info) != 0);
    put("\r\n");
}

static HWND plain(const char *name, int slot, const char *class_name, HWND parent, int x, int y, int cx, int cy) {
    return window(name, slot, class_name, 0, WS_PAGE, "", x, y, cx, cy, parent);
}

static void caret(const char *name) {
    POINT at = {0x55, 0x66};
    put(name);
    put_value(" got", (DWORD)GetCaretPos(&at));
    put_value(" x", (DWORD)at.x);
    put_value(" y", (DWORD)at.y);
    put("\r\n");
}

static void ask(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(hwnd, msg, wparam, lparam);
    call_end(name, (DWORD)result);
}

static void focus(const char *name, HWND hwnd, HWND expected) {
    HWND before;
    call_begin(name);
    before = SetFocus(hwnd);
    SetLastError(MARK);
    call_end(name, before == expected);
    state(name);
}

static HWND button(const char *name, int slot, DWORD style, const char *text, int x, HWND parent) {
    HWND made = window(name, slot, "SakeButton", 0, style, text, x, 302, 97, 21, parent);
    SendMessageA(made, WM_SETFONT, (WPARAM)small, 1);
    return made;
}

void entry(void) {
    HWND app;
    HWND main_form;
    HWND form;
    HWND welcome;
    HWND inner;
    HWND page;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(SCENARIO ": start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("riched20", LoadLibraryA("RICHED20.DLL") != NULL);
    put("\r\n");
    last_key();
    small = pick_font(-12, 400);
    add("SakeForm", (HBRUSH)16);
    add("SakePage", (HBRUSH)6);
    inherit("BUTTON", "SakeButton", button_proc, 3, 4);
    inherit("RichEdit20A", "SakeViewer", derived_proc, 5, 5);
    app = CreateWindowExA(0, "SakeForm", "app", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, module, NULL);
    watch(0, app, "app");
    page_brush = CreateSolidBrush(GetSysColor(5));
    face_brush = CreateSolidBrush(GetSysColor(15));
    quiet_wait();
    main_form = CreateWindowExA(0, "SakeForm", "main", 0x06CF0000u, 1, 95, 320, 240, app, NULL, module, NULL);
    form = CreateWindowExA(0, "SakeForm", "form", 0x06CA0000u, 214, 174, 596, 371, main_form, NULL, module, NULL);
    watch(1, form, "form");
    inner = plain("inner", 6, "SakeForm", form, 0, 0, 580, 289);
    page = plain("page", 7, "SakeForm", inner, 46, 66, 487, 219);
    welcome = plain("welcome", 2, "SakePage", form, 0, 0, 580, 289);
    next = button("next", 4, 0x44010001u, "&Next >", 362, form);
    standard = next;
    reveal(next);
    viewer = window("viewer", 5, "SakeViewer", 0x200, WS_VIEWER, "", 0, 24, 487, 189, page);
    SendMessageA(viewer, WM_SETTEXT, 0, 0);
    SendMessageA(viewer, WM_SETFONT, (WPARAM)small, 1);
    SendMessageA(viewer, EM_LIMITTEXT, 0, 0);
    SendMessageA(viewer, EM_SETMODIFY, 0, 0);
    SendMessageA(viewer, EM_SETBKGNDCOLOR, 0, 0xFFFFFF);
    SendMessageA(viewer, EM_SETEVENTMASK, 0, ENM_LINK);
    SendMessageA(viewer, EM_AUTOURLDETECT, 1, 0);
    SetWindowPos(viewer, NULL, 0, 0, 0, 0, 0x13u);
    SendMessageA(viewer, EM_EXLIMITTEXT, 0, 0x7FFFFFFE);
    reveal(welcome);
    SendMessageA(form, WM_CHANGEUISTATE, 3, 0);
    ShowWindow(form, 1);
    deliver();
    quiet_wait();
    logging = 1;
    stream("rtf", SF_RTF, DOCUMENT, 4096);
    stream("text", SF_TEXT, DOCUMENT, 4096);
    reveal(viewer);
    reveal(page);
    reveal(inner);
    call_begin("hide");
    call_end("hide", (DWORD)SetWindowPos(welcome, NULL, 0, 0, 0, 0, 0x97u));
    back = button("back", 3, 0x44010000u, "< &Back", 265, form);
    reveal(back);
    GetClientRect(viewer, &rect);
    put_rect("client", &rect);
    put_value(" style", (DWORD)GetWindowLongA(viewer, GWL_STYLE));
    put("\r\n");
    focus("focus.viewer", viewer, next);
    caret("caret.viewer");
    ask("app", viewer, 0xB029u, 0, 0);
    deliver();
    state("drained");
    GetWindowRect(viewer, &rect);
    ask("hittest", viewer, WM_NCHITTEST, 0, (LPARAM)(((rect.top + 40) << 16) | (rect.left + 40)));
    ask("keyup", viewer, WM_KEYUP, 13, (LPARAM)0xC01C0001u);
    ask("dlgcode", viewer, WM_GETDLGCODE, 0, 0);
    ask("cues", form, WM_CHANGEUISTATE, 0x10002u, 0);
    focus("focus.back", back, viewer);
    caret("caret.back");
    ask("app", back, 0xB029u, 0, 0);
    deliver();
    quiet_wait();
    picture("back", form, 265, 302, 97, 21);
    picture("next", form, 362, 302, 97, 21);
    picture("viewer", form, 44, 88, 491, 193);
    call_begin("again");
    call_end("again", (DWORD)InvalidateRect(viewer, NULL, 1));
    deliver();
    ask("keyup", back, WM_KEYUP, 9, (LPARAM)0xC00F0001u);
    ask("dlgcode", back, WM_GETDLGCODE, 0, 0);
    ask("cues", form, WM_CHANGEUISTATE, 0x10002u, 0);
    focus("focus.next", next, back);
    deliver();
    quiet_wait();
    picture("back", form, 265, 302, 97, 21);
    picture("next", form, 362, 302, 97, 21);
    ask("keyup", next, WM_KEYUP, 9, (LPARAM)0xC00F0001u);
    ask("dlgcode", next, WM_GETDLGCODE, 0, 0);
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
