/*
 * 体験版 c02c の使用許諾のページと同じ手順を、日本語の文書で行う縦断シナリオ (日本語版 Windows の 932)。GetClassInfoA(NULL, "RICHEDIT") の
 * クラスを元にした隠れた子を作り、体験版と同じ順でメッセージを送る。文書は RTF でないので、SF_RTF の EM_STREAMIN は断られ、
 * SF_TEXT で読み直す。文書は体験版の始めの行と、半角の片仮名と 0x5C を含む字。
 */
#include "winlog.h"
#include "derived.h"
#include "richtext.h"
#include "richdoc.h"

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);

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
    drain();
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("richja: end\r\n");
    ExitProcess(42);
}
