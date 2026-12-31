/*
 * ole32 の SetErrorInfo・GetErrorInfo・CLSIDFromProgID・CoInitializeSecurity。
 *
 * 関数は GetProcAddress で引く。各行の終わりに `=HRESULT` と、変わったときの最後のエラー (`!値`) を書く。
 */
#include "row.h"

typedef long HRESULT;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT HRESULT WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);

typedef HRESULT(WINAPI *Set)(DWORD reserved, void *info);
typedef HRESULT(WINAPI *Get)(DWORD reserved, void **info);
typedef HRESULT(WINAPI *Lookup)(const WORD *name, DWORD *clsid);
typedef HRESULT(WINAPI *Secure)(void *descriptor, long count, void *services, void *reserved, DWORD level, DWORD impersonation, void *list, DWORD capabilities, void *reserved3);

static HMODULE ole;
static Set set_error;
static Get get_error;
static Lookup lookup;
static Secure secure;

static void found(const char *name) {
    add_text(name);
    add('=');
    add(GetProcAddress(ole, name) != NULL ? '1' : '0');
    finish();
}

static void answer(HRESULT result) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)result);
    add_error(error);
}

static void errors(const char *name, DWORD reserved) {
    void *info = (void *)0x7777;
    add_text(name);
    SetLastError(MARK);
    answer(set_error(reserved, NULL));
    SetLastError(MARK);
    answer(get_error(reserved, &info));
    add(' ');
    add_number((DWORD)(SIZE_T)info);
    finish();
}

static void prog(const char *name, const char *text, int no_text) {
    static WORD wide[300];
    DWORD id[4] = {0xCCCCCCCC, 0xCCCCCCCC, 0xCCCCCCCC, 0xCCCCCCCC};
    int length = 0;
    for (; text[length] != 0 && length < 299; length++) {
        wide[length] = (WORD)text[length];
    }
    wide[length] = 0;
    add_text(name);
    SetLastError(MARK);
    answer(lookup(no_text ? NULL : wide, id));
    for (int at = 0; at < 4; at++) {
        add(' ');
        add_hex(id[at], 8);
    }
    finish();
}

static void security(const char *name, void *descriptor, long count, DWORD level, DWORD impersonation, DWORD capabilities) {
    add_text(name);
    SetLastError(MARK);
    answer(secure(descriptor, count, NULL, NULL, level, impersonation, NULL, capabilities, NULL));
    finish();
}

static DWORD junk[8];

/* 初期化し直して一度呼んだ答えの一文字: `o` = S_OK、`i` = E_INVALIDARG、他は `?`。 */
static char one(long count, DWORD level, DWORD impersonation, DWORD capabilities) {
    CoInitialize(NULL);
    HRESULT result = secure(NULL, count, NULL, NULL, level, impersonation, NULL, capabilities, NULL);
    CoUninitialize();
    return result == 0 ? 'o' : (DWORD)result == 0x80070057u ? 'i' : '?';
}

static void sweep(void) {
    for (DWORD level = 0; level < 8; level++) {
        add_text("levels.");
        add_number(level);
        add(' ');
        for (DWORD impersonation = 0; impersonation < 6; impersonation++) {
            add(one(-1, level, impersonation, 0));
        }
        finish();
    }
    for (DWORD level = 0; level < 7; level++) {
        add_text("bits.");
        add_number(level);
        add(' ');
        for (int bit = 0; bit < 32; bit++) {
            add(one(-1, level, 3, 1u << bit));
        }
        finish();
    }
    for (int first = 0; first < 16; first++) {
        add_text("pairs.");
        add_number(first);
        add(' ');
        for (int second = 0; second < 16; second++) {
            add(one(-1, 2, 3, (1u << first) | (1u << second)));
        }
        finish();
    }
}

static void capable(const char *name, void *reserved, void *list, long count, DWORD capabilities, void *reserved3) {
    CoInitialize(NULL);
    add_text(name);
    SetLastError(MARK);
    answer(secure(NULL, count, NULL, reserved, 1, 3, list, capabilities, reserved3));
    finish();
    CoUninitialize();
}
static const WORD wide_name[] = {'S', 'h', 'e', 'l', 'l', '.', 'E', 'x', 'p', 'l', 'o', 'r', 'e', 'r', 0};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comerrs: start\r\n");
    ole = LoadLibraryA("ole32.dll");
    found("GetErrorInfo");
    found("SetErrorInfo");
    found("CLSIDFromProgID");
    found("CoInitializeSecurity");
    set_error = (Set)GetProcAddress(ole, "SetErrorInfo");
    get_error = (Get)GetProcAddress(ole, "GetErrorInfo");
    lookup = (Lookup)GetProcAddress(ole, "CLSIDFromProgID");
    secure = (Secure)GetProcAddress(ole, "CoInitializeSecurity");

    if (set_error != NULL && get_error != NULL) {
        errors("errors.before", 0);
        errors("errors.reserved", 1);
    }
    prog("prog.before", "Shell.Explorer.2", 0);
    prog("prog.before.again", "Shell.Explorer.2", 0);
    security("secure.before", NULL, -1, 1, 3, 0);

    add_text("init");
    answer(CoInitialize(NULL));
    finish();
    if (set_error != NULL && get_error != NULL) {
        errors("errors.inside", 0);
    }
    prog("prog.explorer", "Shell.Explorer.2", 0);
    prog("prog.case", "shell.EXPLORER", 0);
    prog("prog.one", "Shell.Explorer.1", 0);
    prog("prog.braced", "{8856F961-340A-11D0-A96B-00C04FD705A2}", 0);
    prog("prog.empty", "", 0);
    prog("prog.null", "", 1);
    prog("prog.again", "Shell.Explorer.2", 0);
    add_text("prog.null.out");
    SetLastError(MARK);
    answer(lookup(wide_name, NULL));
    finish();

    security("secure.level.bad", NULL, -1, 7, 3, 0);
    security("secure.imp.zero", NULL, -1, 1, 0, 0);
    security("secure.imp.bad", NULL, -1, 1, 5, 0);
    security("secure.count.zero", NULL, 0, 1, 3, 0);
    security("secure.first", NULL, -1, 1, 3, 0);
    security("secure.again", NULL, -1, 1, 3, 0);
    security("secure.again.bad", NULL, -1, 7, 3, 0);
    CoUninitialize();
    add_text("init.again");
    answer(CoInitialize(NULL));
    finish();
    security("secure.reinit", NULL, -1, 0, 2, 0);
    CoUninitialize();
    add_text("init.third");
    answer(CoInitialize(NULL));
    finish();
    security("secure.minus.two", NULL, -2, 1, 3, 0);
    security("secure.count.two", NULL, 2, 1, 3, 0);
    security("secure.level.six", NULL, -1, 6, 4, 0);
    CoUninitialize();
    security("secure.after.bad", NULL, -1, 7, 3, 0);
    security("secure.after", NULL, -1, 0, 2, 0);
    capable("caps.mutual", NULL, NULL, -1, 0x1, NULL);
    capable("caps.secure.refs", NULL, NULL, -1, 0x2, NULL);
    capable("caps.access", NULL, NULL, -1, 0x4, NULL);
    capable("caps.appid", NULL, NULL, -1, 0x8, NULL);
    capable("caps.static", NULL, NULL, -1, 0x20, NULL);
    capable("caps.dynamic", NULL, NULL, -1, 0x40, NULL);
    capable("caps.any", NULL, NULL, -1, 0x80, NULL);
    capable("caps.both", NULL, NULL, -1, 0x60, NULL);
    capable("caps.fullsic", NULL, NULL, -1, 0x100, NULL);
    capable("caps.default", NULL, NULL, -1, 0x800, NULL);
    capable("caps.require", NULL, NULL, -1, 0x200, NULL);
    capable("caps.nocustom", NULL, NULL, -1, 0x2000, NULL);
    capable("caps.disableaaa", NULL, NULL, -1, 0x1000, NULL);
    capable("caps.high", NULL, NULL, -1, 0x80000000, NULL);
    capable("reserved.one", junk, NULL, -1, 0, NULL);
    capable("reserved.three", NULL, NULL, -1, 0, junk);
    capable("list.empty", NULL, junk, -1, 0, NULL);
    sweep();
    put("comerrs: end\r\n");
    ExitProcess(42);
}
