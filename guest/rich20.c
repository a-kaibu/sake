/*
 * RichEdit20A を元にしたゲストのクラスの隠れた子に文書を流し込む縦断シナリオ (kernel32 の LoadLibraryA、user32 の GetClassInfoA・
 * CreateWindowExA・CallWindowProcA・SendMessageA・SetWindowPos)。体験版 c02c の Inno Setup の子 trial.tmp の TRichEditViewer は、
 * riched20.dll だけを読み込んで RichEdit20A を受け継ぐ (guest/richview.c は、riched32.dll の RICHEDIT を受け継ぐ)。
 *
 * 元の手続きに渡すメッセージと答え、親のページに届くメッセージを入れ子の深さをつけて書く。番地とハンドルの引数は書かない。
 */
#include "winlog.h"
#include "derived.h"
#include "richtext.h"

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);

static void read_back(const char *name) {
    static char content[256];
    int saved = logging;
    logging = 0;
    put_value(name, (DWORD)SendMessageA(viewer, WM_GETTEXT, 256, (LPARAM)content));
    logging = saved;
    put(" ");
    put(content);
    put("\r\n");
}

void entry(void) {
    static char class_name[64];
    WNDCLASSA wc;
    WNDCLASSA info;
    HWND form;
    HWND page;
    HWND first;
    HINSTANCE rich20;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rich20: start\r\n");
    module = GetModuleHandleA(NULL);
    class_info("before.richedit20a", NULL, "RichEdit20A", &info);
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
    put("\r\n");
    class_info("richedit", NULL, "RICHEDIT", &info);
    class_info("richedit20w", NULL, "RichEdit20W", &info);
    class_info("own.richedit20a", module, "RichEdit20A", &info);
    class_info("richedit20a", NULL, "RichEdit20A", &info);
    class_info("richedit20a.lower", NULL, "richedit20a", &info);
    inherited[2] = info.proc;
    inherited[3] = info.proc;
    wc = info;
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
    prepare_rich20();
    stream("rtf.plain", SF_RTF, "not a document", 4096);
    stream("text", SF_TEXT, "first line\r\nsecond line\r\n", 9);
    read_back("gettext");
    stream("rtf.again", SF_RTF, "not a document", 4096);
    stream("text.long", SF_TEXT, "first line\r\nsecond line\r\n\r\nlast\tline", 4096);
    read_back("gettext");
    tell("uistate", WM_UPDATEUISTATE, 0x30001u, 0);
    tell("uistate.again", WM_UPDATEUISTATE, 0x30001u, 0);
    drain();
    first = viewer;
    viewer = window("second", 3, "SakeViewer", 0x200, WS_VIEWER, "", 5, 6, 200, 100, page);
    put_family("second", viewer);
    tell("second.settext", WM_SETTEXT, 0, (LPARAM)"set text");
    state("second.settext");
    read_back("gettext");
    stream("second.text", SF_TEXT, "one\ntwo\rthree", 4096);
    call_begin("destroy.first");
    call_end("destroy.first", (DWORD)DestroyWindow(first));
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("rich20: end\r\n");
    ExitProcess(42);
}
