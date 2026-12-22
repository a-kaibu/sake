/*
 * 体験版 c02c の使用許諾のページと同じ手順を、日本語の文書で行う縦断シナリオ (日本語版 Windows の 932)。riched20.dll だけを読み込んで
 * RichEdit20A を受け継いだ隠れた子を作り、体験版と同じ順でメッセージを送る。文書は RTF でないので、SF_RTF の EM_STREAMIN は断られ、
 * SF_TEXT で読み直す (guest/richja.c は RICHEDIT で同じことをする)。
 */
#include "winlog.h"
#include "derived.h"
#include "richtext.h"
#include "richdoc.h"

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);

void entry(void) {
    WNDCLASSA wc;
    WNDCLASSA info;
    HWND form;
    HWND page;
    HINSTANCE rich20;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rich20ja: start\r\n");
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
    class_info("own.richedit20a", module, "RichEdit20A", &info);
    inherited[2] = info.proc;
    wc = info;
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.instance = module;
    wc.class_name = "SakeViewer";
    put_value("class.viewer", RegisterClassA(&wc) != 0);
    put("\r\n");
    viewer = window("viewer", 2, "SakeViewer", 0x200, WS_VIEWER, "", 0, 22, 487, 189, page);
    prepare_rich20();
    stream("rtf", SF_RTF, DOCUMENT, 4096);
    stream("text", SF_TEXT, DOCUMENT, 4096);
    content("content");
    drain();
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("rich20ja: end\r\n");
    ExitProcess(42);
}
