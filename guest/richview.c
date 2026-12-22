/*
 * システムのクラスの情報と、RICHEDIT を元にしたゲストのクラスの隠れた子に文書を流し込む縦断シナリオ (kernel32 の LoadLibraryA、user32 の
 * GetClassInfoA・CreateWindowExA・CallWindowProcA・SendMessageA・SetWindowPos)。体験版 c02c の Inno Setup の子 trial.tmp は、使用許諾の
 * ページに TRichEditViewer を作る: riched20.dll と riched32.dll を読み込み、GetClassInfoA(NULL, "RICHEDIT") のクラスの手続きだけを
 * 自分のものに替えて登録し、元の手続きは CallWindowProcA で呼ぶ。EDIT と LISTBOX のクラスの情報も同じように問う。
 *
 * 元の手続きに渡すメッセージと答え、親のページに届くメッセージを入れ子の深さをつけて書く。番地とハンドルの引数は書かない。
 */
#include "winlog.h"

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *info);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT void *WINAPI GetStockObject(int object);

#define WS_FORM 0x06CA0000u
#define WS_PAGE 0x46000000u
#define WS_VIEWER 0x44210844u
#define WM_SETTEXT 0x000Cu
#define WM_SETFONT 0x0030u
#define WM_NOTIFY 0x004Eu
#define WM_COMMAND 0x0111u
#define EM_SETMODIFY 0x00B9u
#define EM_GETMODIFY 0x00B8u
#define EM_LIMITTEXT 0x00C5u
#define EM_GETLIMITTEXT 0x00D5u
#define EM_EXLIMITTEXT 0x0435u
#define EM_SETBKGNDCOLOR 0x0443u
#define EM_STREAMIN 0x0449u
#define SF_TEXT 1u
#define SF_RTF 2u

typedef DWORD(CALLBACK *EDITSTREAMCALLBACK)(DWORD cookie, unsigned char *buffer, LONG size, LONG *count);

typedef struct {
    DWORD cookie;
    DWORD error;
    EDITSTREAMCALLBACK callback;
} EDITSTREAM;

typedef struct {
    const char *text;
    int length;
    int at;
    int step;
} SOURCE;

static HINSTANCE module;
static WNDPROC inherited;
static HWND viewer;

static int hides_arguments(UINT msg) {
    return msg == WM_SETTEXT || msg == WM_GETTEXT || msg == WM_SETFONT || msg == EM_STREAMIN || msg == WM_COMMAND || msg == WM_NOTIFY;
}

static LRESULT pass(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (hwnd == viewer) {
        return CallWindowProcA(inherited, hwnd, msg, wparam, lparam);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD error = GetLastError();
    name_first(hwnd);
    if (viewer == NULL && is_watched(hwnd) && watched[2] == hwnd) {
        viewer = hwnd;
    }
    SetLastError(error);
    if (unlogged(msg, lparam)) {
        return pass(hwnd, msg, wparam, lparam);
    }
    if (hides_arguments(msg)) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" error", error);
        if (msg == WM_COMMAND) {
            put_value(" wparam", wparam);
            put_window(" window", (HWND)lparam);
        }
        if (msg == WM_NOTIFY) {
            put_value(" code", ((const DWORD *)lparam)[2]);
        }
        put("\r\n");
        depth++;
        SetLastError(error);
    } else {
        enter(hwnd, msg, wparam, lparam);
    }
    result = pass(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static void class_info(const char *name, HINSTANCE instance, LPCSTR class_name, WNDCLASSA *info) {
    int i;
    BOOL found;
    DWORD error;
    for (i = 0; i < (int)sizeof(*info); i++) {
        ((unsigned char *)info)[i] = 0xAA;
    }
    SetLastError(MARK);
    found = GetClassInfoA(instance, class_name, info);
    error = GetLastError();
    put(name);
    put_value(" found", found != 0);
    put_value(" error", error);
    if (found) {
        put_value(" style", info->style);
        put_value(" proc", info->proc != NULL);
        put_value(" class_extra", (DWORD)info->class_extra);
        put_value(" window_extra", (DWORD)info->window_extra);
        put_value(" instance", info->instance == NULL ? 0 : info->instance == module ? 1 : 2);
        put_value(" icon", info->icon != NULL);
        put_value(" cursor", info->cursor == LoadCursorA(NULL, (LPCSTR)32512) ? 1 : info->cursor == LoadCursorA(NULL, (LPCSTR)32513) ? 2 : info->cursor == NULL ? 0 : 3);
        put_value(" background", (DWORD)info->background);
        put_value(" menu", (DWORD)info->menu_name);
        put_value(" same_name", info->class_name == class_name);
    } else {
        put_value(" kept", info->style == 0xAAAAAAAAu);
    }
    put("\r\n");
}

static HWND window(const char *name, int slot, const char *class_name, DWORD ex_style, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    HWND made;
    call_begin(name);
    name_next(slot, name);
    made = CreateWindowExA(ex_style, class_name, "", style, x, y, cx, cy, parent, NULL, module, NULL);
    call_end(name, made != NULL);
    return made;
}

static void tell(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(viewer, msg, wparam, lparam);
    call_end(name, (DWORD)result);
}

static void state(const char *name) {
    int saved = logging;
    DWORD length;
    DWORD limit;
    DWORD modified;
    logging = 0;
    length = (DWORD)SendMessageA(viewer, WM_GETTEXTLENGTH, 0, 0);
    limit = (DWORD)SendMessageA(viewer, EM_GETLIMITTEXT, 0, 0);
    modified = (DWORD)SendMessageA(viewer, EM_GETMODIFY, 0, 0);
    logging = saved;
    put(name);
    put_value(" length", length);
    put_value(" limit", limit);
    put_value(" modified", modified);
    put("\r\n");
}

static DWORD CALLBACK feed(DWORD cookie, unsigned char *buffer, LONG size, LONG *count) {
    SOURCE *source = (SOURCE *)cookie;
    int i;
    int wanted = size < source->step ? size : source->step;
    for (i = 0; i < wanted && source->at < source->length; i++) {
        buffer[i] = (unsigned char)source->text[source->at++];
    }
    *count = i;
    indent();
    put_value("feed size", (DWORD)size);
    put_value(" given", (DWORD)i);
    put_value(" error", GetLastError());
    put("\r\n");
    return 0;
}

static void stream(const char *name, UINT format, const char *text, int step) {
    SOURCE source;
    EDITSTREAM how;
    source.text = text;
    source.at = 0;
    source.step = step;
    for (source.length = 0; text[source.length] != 0; source.length++) {
    }
    how.cookie = (DWORD)&source;
    how.error = 0;
    how.callback = feed;
    tell(name, EM_STREAMIN, format, (LPARAM)&how);
    put_value("stream.error", how.error);
    put("\r\n");
    state(name);
}

void entry(void) {
    static char class_name[64];
    static char content[256];
    WNDCLASSA wc;
    WNDCLASSA info;
    HWND form;
    HWND page;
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
    wc.proc = proc;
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
    page = window("page", 1, "SakePage", 0, WS_PAGE, 0, 0, 487, 219, form);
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
    inherited = info.proc;
    wc.style = 0xB;
    wc.proc = proc;
    wc.instance = module;
    wc.class_name = "SakeViewer";
    put_value("class.viewer", RegisterClassA(&wc) != 0);
    put("\r\n");
    window("viewer", 2, "SakeViewer", 0x200, WS_VIEWER, 0, 22, 487, 189, page);
    put_family("viewer", viewer);
    GetClassNameA(viewer, class_name, 64);
    put("viewer.class ");
    put(class_name);
    put("\r\n");
    state("fresh");
    tell("settext.null", WM_SETTEXT, 0, 0);
    tell("setfont", WM_SETFONT, (WPARAM)GetStockObject(17), 1);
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
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put("richview: end\r\n");
    ExitProcess(42);
}
