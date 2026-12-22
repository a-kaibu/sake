/*
 * 体験版 c02c の使用許諾のページと同じ手順を、日本語の文書で行う縦断シナリオ (日本語版 Windows の 932)。GetClassInfoA(NULL, "RICHEDIT") の
 * クラスを元にした隠れた子を作り、体験版と同じ順でメッセージを送る。文書は RTF でないので、SF_RTF の EM_STREAMIN は断られ、
 * SF_TEXT で読み直す。二バイト文字の途中で切れる呼び返しでも読む。文書は体験版の始めの行と、半角の片仮名と 0x5C を含む字。
 */
#include "winlog.h"
#include "derived.h"
#include "richtext.h"

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT int WINAPI lstrcmpA(LPCSTR left, LPCSTR right);

/* 932 の文書。 */
static const char DOCUMENT[] =
    "\x81""u\x89\xb4\x82\xc6\x96\x85\x82\xcc\x8d""Z\x93\xe0\x83""v\x83\x8c\x83""C\x81""`\x96\x85"""
    "\x82\xcd\x92""N\x82\xc9\x82\xe0\x93""n\x82\xb3\x82\xc8\x82\xa2\x81""` \x91\xcc\x8c\xb1\x94"""
    "\xc5\x81""v\x82\xc5\x82\xb7\x81""B\r\n"
    "\x83""Q\x81""[\x83\x80\x92\x86\x82\xcc\x82""g\x83""V\x81""[\x83\x93\x82\xf0\x82\xd0\x82\xc6"""
    "\x82\xc2\x82\xbe\x82\xaf\x8a""y\x82\xb5\x82\xde\x82\xb1\x82\xc6\x82\xaa\x82\xc5\x82\xab\x82\xdc"""
    "\x82\xb7\x81""B\r\n"
    "\r\n"
    "\x81\xa6\x92\x8d\x88\xd3\x93""_\r\n"
    "\x83""J\x83""^\x83""J\x83""i \xb6\xc0\xb6\xc5"" ABC \x83\x5c\x95\x5c""\r\n";

static void content(const char *name) {
    static char text[512];
    int saved = logging;
    logging = 0;
    put(name);
    put_value(" got", (DWORD)SendMessageA(viewer, WM_GETTEXT, 512, (LPARAM)text));
    put_value(" same", lstrcmpA(text, DOCUMENT) == 0);
    put("\r\n");
    logging = saved;
}

void entry(void) {
    WNDCLASSA wc;
    HWND form;
    HWND page;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("richja: start\r\n");
    put_value("document", (DWORD)sizeof DOCUMENT - 1);
    put("\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = (HBRUSH)16;
    wc.menu_name = NULL;
    wc.class_name = "SakePage";
    put_value("class.page", RegisterClassA(&wc) != 0);
    form = CreateWindowExA(0, "SakePage", "SakePage", WS_FORM, 214, 174, 596, 371, NULL, NULL, module, NULL);
    page = CreateWindowExA(0, "SakePage", NULL, WS_PAGE, 0, 0, 487, 219, form, NULL, module, NULL);
    watch(0, form, "form");
    watch(1, page, "page");
    put_value(" riched20", LoadLibraryA("RICHED20.DLL") != NULL);
    put_value(" riched32", LoadLibraryA("RICHED32.DLL") != NULL);
    put_value(" found", GetClassInfoA(NULL, "RICHEDIT", &wc) != 0);
    inherited[2] = wc.proc;
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.instance = module;
    wc.class_name = "SakeViewer";
    put_value(" class.viewer", RegisterClassA(&wc) != 0);
    put("\r\n");
    drain();
    viewer = window("viewer", 2, "SakeViewer", 0x200, WS_VIEWER, "", 0, 22, 487, 189, page);
    logging = 1;
    tell("settext.null", WM_SETTEXT, 0, 0);
    tell("setfont", WM_SETFONT, (WPARAM)GetStockObject(17), 1);
    tell("limit.zero", EM_LIMITTEXT, 0, 0);
    tell("modify.off", EM_SETMODIFY, 0, 0);
    tell("background", EM_SETBKGNDCOLOR, 0, 0xFFFFFF);
    call_begin("keep");
    call_end("keep", (DWORD)SetWindowPos(viewer, NULL, 0, 0, 0, 0, 0x13u));
    tell("limit.wide", EM_EXLIMITTEXT, 0, 0x7FFFFFFE);
    stream("rtf", SF_RTF, DOCUMENT, 4096);
    stream("text", SF_TEXT, DOCUMENT, 4096);
    content("content");
    stream("text.split", SF_TEXT, DOCUMENT, 5);
    content("content.split");
    drain();
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("richja: end\r\n");
    ExitProcess(42);
}
