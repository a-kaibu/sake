/*
 * x64 の SHGetPropertyStoreForWindow と IPropertyStore の全ての方法。guest/winprops.c と同じ場面を、24 バイトの PROPVARIANT と
 * 8 バイトの番地で確かめる。
 */
#include "out.h"
#include "user.h"

typedef long HRESULT;
typedef unsigned short WCHAR;
typedef struct {
    DWORD first;
    unsigned short second;
    unsigned short third;
    unsigned char rest[8];
} GUID;
typedef struct {
    GUID format;
    DWORD id;
} KEY;
typedef struct {
    unsigned short type, reserved1, reserved2, reserved3;
    unsigned long long low, high;
} VARIANT;

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_STORE = {0x886d8eeb, 0x8cf2, 0x4446, {0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99}};
static const GUID IID_PERSIST = {0x0000010c, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
#define APP_FORMAT {0x9f4c2855, 0x9f79, 0x4b39, {0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3}}
static const KEY KEY_ID = {APP_FORMAT, 5};
static const KEY KEY_COMMAND = {APP_FORMAT, 2};
static const KEY KEY_NAME = {APP_FORMAT, 4};
static const KEY KEY_PIN = {APP_FORMAT, 9};
static const KEY KEY_ICON = {APP_FORMAT, 3};
static const KEY KEY_HIDE = {APP_FORMAT, 8};

#define VT_EMPTY 0
#define VT_BOOL 11
#define VT_LPWSTR 31
#define MARK 1234u

IMPORT HRESULT WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);
IMPORT HRESULT WINAPI PropVariantClear(VARIANT *value);
IMPORT HRESULT WINAPI SHGetPropertyStoreForWindow(HWND window, const GUID *iid, void **store);

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *COUNTFN)(void *self, DWORD *count);
typedef HRESULT(WINAPI *ATFN)(void *self, DWORD index, KEY *key);
typedef HRESULT(WINAPI *GETFN)(void *self, const KEY *key, VARIANT *value);
typedef HRESULT(WINAPI *SETFN)(void *self, const KEY *key, const VARIANT *value);
typedef HRESULT(WINAPI *COMMITFN)(void *self);

#define CALL(object, slot, type) ((type)(*(void ***)(object))[slot])

static void show(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void show_text(const WCHAR *text) {
    static char narrow[128];
    DWORD i = 0;
    while (text[i] != 0 && i < 100) {
        narrow[i] = (char)text[i];
        i++;
    }
    narrow[i] = 0;
    put("  text=[");
    put(narrow);
    put("]\r\n");
}

static void count(const char *name, void *store) {
    DWORD found = 0xCCCCCCCCu;
    SetLastError(MARK);
    show(name, CALL(store, 3, COUNTFN)(store, &found));
    line("  count", found);
}

static void at(const char *name, void *store, DWORD index) {
    KEY key;
    DWORD i;
    unsigned char *bytes = (unsigned char *)&key;
    for (i = 0; i < sizeof key; i++) {
        bytes[i] = 0xCC;
    }
    SetLastError(MARK);
    show(name, CALL(store, 4, ATFN)(store, index, &key));
    line("  format", key.format.first);
    line("  id", key.id);
}

static void get(const char *name, void *store, const KEY *key, const WCHAR *given) {
    VARIANT value;
    DWORD i;
    unsigned char *bytes = (unsigned char *)&value;
    for (i = 0; i < sizeof value; i++) {
        bytes[i] = 0xCC;
    }
    SetLastError(MARK);
    show(name, CALL(store, 5, GETFN)(store, key, &value));
    line("  type", value.type);
    if (value.type == VT_LPWSTR) {
        show_text((const WCHAR *)value.low);
        line("  same pointer", (const WCHAR *)value.low == given);
        show("  clear", PropVariantClear(&value));
    } else {
        line("  low", (DWORD)value.low);
        line("  low upper", (DWORD)(value.low >> 32));
        line("  tail", (DWORD)value.high);
    }
}

static void set(const char *name, void *store, const KEY *key, unsigned short type, unsigned long long low) {
    VARIANT value = {0, 0, 0, 0, 0, 0};
    value.type = type;
    value.low = low;
    SetLastError(MARK);
    show(name, CALL(store, 6, SETFN)(store, key, &value));
}

static void *open_store(const char *name, HWND window, const GUID *iid) {
    void *store = (void *)0xDDDDDDDDDDDDDDDDull;
    HRESULT hr;
    SetLastError(MARK);
    hr = SHGetPropertyStoreForWindow(window, iid, &store);
    show(name, hr);
    line("  out", store == NULL ? 0u : store == (void *)0xDDDDDDDDDDDDDDDDull ? 2u : 1u);
    return hr == 0 ? store : NULL;
}

static void release(const char *name, void *store) {
    if (store != NULL) {
        line(name, CALL(store, 2, REFFN)(store));
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

void entry(void) {
    static const WCHAR id[] = L"Sake.Guest.App";
    static const WCHAR command[] = L"sake --open";
    WNDCLASSA wc;
    HWND window, other;
    void *store, *again, *unknown, *got;
    unsigned char *bytes = (unsigned char *)&wc;
    DWORD i;
    out = GetStdHandle((DWORD)-11);
    for (i = 0; i < sizeof wc; i++) {
        bytes[i] = 0;
    }
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeProps";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeProps", "props", 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, wc.instance, NULL);
    other = CreateWindowExA(0, "SakeProps", "other", 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, wc.instance, NULL);

    store = open_store("before com", window, &IID_STORE);
    release("  release", store);
    CoInitialize(NULL);
    store = open_store("store", window, &IID_STORE);
    again = open_store("store again", window, &IID_STORE);
    line("  same object", store == again);
    unknown = open_store("unknown", window, &IID_UNKNOWN);
    line("  same object", unknown == store);
    release("  release unknown", unknown);
    release("  release again", again);
    open_store("persist", window, &IID_PERSIST);
    open_store("null window", NULL, &IID_STORE);
    open_store("bad window", (HWND)0x7FFFFFF0u, &IID_STORE);

    SetLastError(MARK);
    got = (void *)0xDDDDDDDDDDDDDDDDull;
    show("qi unknown", CALL(store, 0, QIFN)(store, &IID_UNKNOWN, &got));
    line("  same", got == store);
    release("  release", got);
    got = (void *)0xDDDDDDDDDDDDDDDDull;
    SetLastError(MARK);
    show("qi persist", CALL(store, 0, QIFN)(store, &IID_PERSIST, &got));
    line("  null", got == NULL);
    line("add ref", CALL(store, 1, REFFN)(store));
    line("release once", CALL(store, 2, REFFN)(store));

    count("count new", store);
    get("get unset", store, &KEY_ID, NULL);
    at("at empty", store, 0);
    set("set id", store, &KEY_ID, VT_LPWSTR, (unsigned long long)id);
    get("get id", store, &KEY_ID, id);
    count("count one", store);
    set("set command", store, &KEY_COMMAND, VT_LPWSTR, (unsigned long long)command);
    set("set name", store, &KEY_NAME, VT_LPWSTR, (unsigned long long)command);
    set("set pin", store, &KEY_PIN, VT_BOOL, 0xFFFF);
    set("set icon", store, &KEY_ICON, VT_LPWSTR, (unsigned long long)command);
    set("set hide", store, &KEY_HIDE, VT_BOOL, 0);
    count("count six", store);
    for (i = 0; i < 7; i++) {
        at("at", store, i);
    }
    get("get pin", store, &KEY_PIN, NULL);
    get("get hide", store, &KEY_HIDE, NULL);
    get("get icon", store, &KEY_ICON, command);
    set("set empty text on existing", store, &KEY_ID, VT_LPWSTR, (unsigned long long)L"");
    get("get id after empty", store, &KEY_ID, id);
    set("remove name", store, &KEY_NAME, VT_EMPTY, 0);
    get("get removed", store, &KEY_NAME, NULL);
    set("remove unset", store, &KEY_NAME, VT_EMPTY, 0);
    count("count after remove", store);
    SetLastError(MARK);
    show("commit", CALL(store, 7, COMMITFN)(store));
    again = open_store("store later", window, &IID_STORE);
    count("count later", again);
    get("get later", again, &KEY_COMMAND, command);
    release("  release later", again);
    again = open_store("store of other", other, &IID_STORE);
    count("count other", again);
    release("  release other", again);
    release("release", store);
    store = open_store("store reopened", window, &IID_STORE);
    count("count reopened", store);
    DestroyWindow(window);
    count("count destroyed", store);
    get("get destroyed", store, &KEY_COMMAND, command);
    set("set destroyed", store, &KEY_ID, VT_LPWSTR, (unsigned long long)id);
    SetLastError(MARK);
    show("commit destroyed", CALL(store, 7, COMMITFN)(store));
    release("release destroyed", store);
    store = open_store("destroyed window", window, &IID_STORE);
    count("count of destroyed", store);
    at("at of destroyed", store, 0);
    get("get of destroyed", store, &KEY_ID, id);
    release("  release", store);
    store = open_store("bad window again", (HWND)0x7FFFFFF0u, &IID_STORE);
    count("count of bad", store);
    get("get of bad", store, &KEY_ID, id);
    set("set of bad", store, &KEY_ID, VT_LPWSTR, (unsigned long long)id);
    set("remove of bad", store, &KEY_ID, VT_EMPTY, 0);
    release("  release", store);

    window = CreateWindowExA(0, "SakeProps", "pair", 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, wc.instance, NULL);
    store = open_store("first of pair", window, &IID_STORE);
    again = open_store("second of pair", window, &IID_STORE);
    set("set by first", store, &KEY_ID, VT_LPWSTR, (unsigned long long)id);
    count("count by second", again);
    get("get by second", again, &KEY_ID, id);
    set("set same again", again, &KEY_ID, VT_LPWSTR, (unsigned long long)id);
    set("set other text", again, &KEY_ID, VT_LPWSTR, (unsigned long long)command);
    get("get by first", store, &KEY_ID, command);
    set("set empty text", store, &KEY_NAME, VT_LPWSTR, (unsigned long long)L"");
    get("get empty text", store, &KEY_NAME, NULL);
    count("count with empty text", store);
    set("set pin false", store, &KEY_PIN, VT_BOOL, 0);
    get("get pin false", store, &KEY_PIN, NULL);
    at("at after sets", again, 0);
    at("at after sets", again, 1);
    set("remove id", again, &KEY_ID, VT_EMPTY, 0);
    set("remove name", again, &KEY_NAME, VT_EMPTY, 0);
    set("remove pin", again, &KEY_PIN, VT_EMPTY, 0);
    count("count emptied", store);
    at("at emptied", store, 0);
    release("  release", again);
    release("  release", store);
    DestroyWindow(window);
    CoUninitialize();
    ExitProcess(42);
}
