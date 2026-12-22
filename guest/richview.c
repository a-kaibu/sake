/*
 * システムのクラスの情報と、RICHEDIT を元にしたゲストのクラスの隠れた子に文書を流し込む縦断シナリオ (kernel32 の LoadLibraryA、user32 の
 * GetClassInfoA・CreateWindowExA・CallWindowProcA・SendMessageA・SetWindowPos)。体験版 c02c の Inno Setup の子 trial.tmp は、使用許諾の
 * ページに TRichEditViewer を作る: riched20.dll と riched32.dll を読み込み、GetClassInfoA(NULL, "RICHEDIT") のクラスの手続きだけを
 * 自分のものに替えて登録し、元の手続きは CallWindowProcA で呼ぶ。EDIT と LISTBOX のクラスの情報も同じように問う。
 *
 * 元の手続きに渡すメッセージと答え、親のページに届くメッセージを入れ子の深さをつけて書く。番地とハンドルの引数は書かない。
 */
#include "winlog.h"
#include "derived.h"
#include "richtext.h"

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);

void entry(void) {
    static char class_name[64];
    static char content[256];
    WNDCLASSA wc;
    WNDCLASSA info;
    HWND form;
    HWND page;
    HWND first;
    HINSTANCE rich20;
    HINSTANCE rich32;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("richview: start\r\n");
    module = GetModuleHandleA(NULL);
    class_info("before.richedit", NULL, "RICHEDIT", &info);
    class_info("own.edit", module, "EDIT", &info);
    class_info("edit", NULL, "EDIT", &info);
    class_info("listbox", NULL, "LISTBOX", &info);
    class_info("listbox.lower", NULL, "listbox", &info);
    class_info("button", NULL, "BUTTON", &info);
    class_info("static", NULL, "STATIC", &info);
    class_info("combobox", NULL, "COMBOBOX", &info);
    class_info("scrollbar", NULL, "SCROLLBAR", &info);
    class_info("missing", NULL, "SakeNone", &info);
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
    put("\r\n");
    form = CreateWindowExA(0, "SakePage", "SakePage", WS_FORM, 214, 174, 596, 371, NULL, NULL, module, NULL);
    watch(0, form, "form");
    drain();
    logging = 1;
    page = window("page", 1, "SakePage", 0, WS_PAGE, "", 0, 0, 487, 219, form);
    SetLastError(MARK);
    rich20 = LoadLibraryA("RICHED20.DLL");
    error = GetLastError();
    put_value("load.riched20", rich20 != NULL);
    put_value(" error", error);
    SetLastError(MARK);
    rich32 = LoadLibraryA("RICHED32.DLL");
    error = GetLastError();
    put_value(" riched32", rich32 != NULL);
    put_value(" error", error);
    put_value(" same", rich20 == rich32);
    put("\r\n");
    class_info("own.richedit", module, "RICHEDIT", &info);
    class_info("richedit", NULL, "RICHEDIT", &info);
    wc = info;
    inherited[2] = info.proc;
    inherited[3] = info.proc;
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.instance = module;
    wc.class_name = "SakeViewer";
    put_value("class.viewer", RegisterClassA(&wc) != 0);
    put("\r\n");
    viewer = window("viewer", 2, "SakeViewer", 0x200, WS_VIEWER, "", 0, 22, 487, 189, page);
    put_family("viewer", viewer);
    GetClassNameA(viewer, class_name, 64);
    put("viewer.class ");
    put(class_name);
    put("\r\n");
    state("fresh");
    tell("settext.null", WM_SETTEXT, 0, 0);
    state("cleared");
    tell("setfont", WM_SETFONT, (WPARAM)GetStockObject(17), 1);
    state("fonted");
    tell("limit.zero", EM_LIMITTEXT, 0, 0);
    state("limited");
    tell("modify.off", EM_SETMODIFY, 0, 0);
    tell("background", EM_SETBKGNDCOLOR, 0, 0xFFFFFF);
    call_begin("keep");
    call_end("keep", (DWORD)SetWindowPos(viewer, NULL, 0, 0, 0, 0, 0x13u));
    tell("limit.wide", EM_EXLIMITTEXT, 0, 0x7FFFFFFE);
    state("widened");
    stream("text", SF_TEXT, "first line\r\nsecond line\r\n", 9);
    stream("rtf.plain", SF_RTF, "not a document", 4096);
    stream("rtf", SF_RTF, "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 MS Sans Serif;}}\\f0\\fs16 first line\\par second {\\b bold} line\\par}", 40);
    logging = 0;
    put_value("gettext", (DWORD)SendMessageA(viewer, WM_GETTEXT, 256, (LPARAM)content));
    logging = 1;
    put(" ");
    put(content);
    put("\r\n");
    drain();
stream("rtf.again", SF_RTF, "not a document", 4096);
    first = viewer;
    viewer = window("second", 3, "SakeViewer", 0x200, WS_VIEWER, "", 5, 6, 200, 100, page);
    put_family("second", viewer);
    stream("second.rtf.plain", SF_RTF, "not a document", 4096);
    stream("second.text", SF_TEXT, "one\ntwo\rthree", 4096);
    tell("second.settext", WM_SETTEXT, 0, (LPARAM)"set text");
    state("second.settext");
    call_begin("destroy.first");
    call_end("destroy.first", (DWORD)DestroyWindow(first));
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("richview: end\r\n");
    ExitProcess(42);
}
