/*
 * 道筋から作る IShellItem (shell32 の SHCreateItemFromParsingName) の縦断シナリオ。
 *
 * ファイルを開く窓の初めのフォルダーを渡すアプリは、道筋から項目を作る。作れる道筋と作れない道筋の答え、項目の表示名、親、
 * 属性、比べ方、問える IID と参照の数を書く。
 */
#include "out.h"

typedef long HRESULT;
typedef unsigned short WCHAR;
typedef struct {
    DWORD first;
    unsigned short second;
    unsigned short third;
    unsigned char rest[8];
} GUID;

#define GUID_TAIL {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, GUID_TAIL};
static const GUID IID_DATAOBJECT = {0x0000010e, 0x0000, 0x0000, GUID_TAIL};
static const GUID IID_ITEM = {0x43826d1e, 0xe718, 0x42ee, {0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe}};
static const GUID IID_ITEM2 = {0x7e9fb0d3, 0x919f, 0x4307, {0xab, 0x2e, 0x9b, 0x18, 0x60, 0x31, 0x0c, 0x93}};
static const GUID IID_PERSISTLIST = {0x1079acfc, 0x29bd, 0x11d3, {0x8e, 0x0d, 0x00, 0xc0, 0x4f, 0x68, 0x37, 0xd5}};
static const GUID BHID_OBJECT = {0x3981e224, 0xf559, 0x11d3, {0x8e, 0x3a, 0x00, 0xc0, 0x4f, 0x68, 0x37, 0xd5}};
static const GUID BHID_STREAM = {0x1cebb3ab, 0x7c10, 0x499a, {0xa4, 0x17, 0x92, 0xca, 0x16, 0xc4, 0xcb, 0x83}};
static const GUID IID_FOLDER = {0x000214e6, 0x0000, 0x0000, GUID_TAIL};
static const GUID IID_STREAM = {0x0000000c, 0x0000, 0x0000, GUID_TAIL};

#define MARK 1234u

IMPORT HRESULT WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT void WINAPI CoTaskMemFree(void *memory);
IMPORT DWORD WINAPI GetCurrentDirectoryW(DWORD size, WCHAR *buffer);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *path, void *security);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *path, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE model);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT BOOL WINAPI SetFileAttributesW(const WCHAR *path, DWORD attributes);
IMPORT HRESULT WINAPI SHCreateItemFromParsingName(const WCHAR *path, void *context, const GUID *iid, void **item);

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *BINDFN)(void *self, void *context, const GUID *handler, const GUID *iid, void **out);
typedef HRESULT(WINAPI *PARENTFN)(void *self, void **out);
typedef HRESULT(WINAPI *NAMEFN)(void *self, DWORD form, WCHAR **name);
typedef HRESULT(WINAPI *ATTRFN)(void *self, DWORD mask, DWORD *attributes);
typedef HRESULT(WINAPI *COMPAREFN)(void *self, void *other, DWORD hint, int *order);

#define CALL(object, slot, type) ((type)(*(void ***)(object))[slot])

static WCHAR cwd[260];
static DWORD cwd_length;

static WCHAR lower(WCHAR c) {
    return c >= 'A' && c <= 'Z' ? (WCHAR)(c + 32) : c;
}

static void show_text(const WCHAR *text) {
    static char narrow[600];
    DWORD i = 0, used = 0, same = 0;
    while (same < cwd_length && text[same] != 0 && lower(text[same] == '/' ? '\\' : text[same]) == lower(cwd[same])) {
        same++;
    }
    if (same == cwd_length) {
        const char *mark = "<cwd>";
        while (*mark != 0) {
            narrow[used++] = *mark++;
        }
        i = cwd_length;
    }
    while (text[i] != 0 && used < 500) {
        narrow[used++] = text[i] < 128 ? (char)text[i] : '?';
        i++;
    }
    narrow[used] = 0;
    put("[");
    put(narrow);
    put("]");
}

static void show(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void join(WCHAR *to, const WCHAR *tail) {
    DWORD used = 0, i = 0;
    while (used < cwd_length) {
        to[used] = cwd[used];
        used++;
    }
    while (tail[i] != 0) {
        to[used++] = tail[i++];
    }
    to[used] = 0;
}

static void make_file(const WCHAR *tail, DWORD attributes) {
    static WCHAR path[300];
    join(path, tail);
    HANDLE file = CreateFileW(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    CloseHandle(file);
    if (attributes != 0) {
        SetFileAttributesW(path, attributes);
    }
}

static const DWORD FORMS[] = {0x00000000u, 0x80018001u, 0x80028000u, 0x80031001u, 0x8004c000u, 0x80058000u,
                              0x80068000u, 0x8007c001u, 0x80080001u, 0x80094001u, 0x12345678u};

static void names(void *item) {
    DWORD i;
    for (i = 0; i < sizeof FORMS / sizeof FORMS[0]; i++) {
        WCHAR *name = (WCHAR *)(void *)0;
        SetLastError(MARK);
        HRESULT hr = CALL(item, 5, NAMEFN)(item, FORMS[i], &name);
        put(" form=");
        put_hex(FORMS[i]);
        put(" hr=");
        put_hex((DWORD)hr);
        put(" error=");
        put_hex(GetLastError());
        if (hr >= 0 && name != NULL) {
            put(" ");
            show_text(name);
            CoTaskMemFree(name);
        }
        put("\r\n");
    }
}

static const DWORD MASKS[] = {0xffffffffu, 0x00000000u, 0x40000000u, 0x20000000u, 0x60010000u, 0x000001ffu};

static void attributes(void *item) {
    DWORD i;
    for (i = 0; i < sizeof MASKS / sizeof MASKS[0]; i++) {
        DWORD found = 0xccccccccu;
        SetLastError(MARK);
        HRESULT hr = CALL(item, 6, ATTRFN)(item, MASKS[i], &found);
        put(" mask=");
        put_hex(MASKS[i]);
        put(" hr=");
        put_hex((DWORD)hr);
        put(" error=");
        put_hex(GetLastError());
        line(" found", found);
    }
}

static void parents(void *item) {
    void *current = item;
    DWORD depth;
    for (depth = 0; depth < 16; depth++) {
        void *parent = (void *)0xccccccccu;
        SetLastError(MARK);
        HRESULT hr = CALL(current, 4, PARENTFN)(current, &parent);
        put(" parent hr=");
        put_hex((DWORD)hr);
        put(" error=");
        put_hex(GetLastError());
        put(parent == NULL ? " null" : "");
        if (hr < 0) {
            put("\r\n");
            break;
        }
        WCHAR *name = (WCHAR *)(void *)0;
        if (CALL(parent, 5, NAMEFN)(parent, 0, &name) >= 0) {
            put(" normal=");
            show_text(name);
            CoTaskMemFree(name);
        }
        name = (WCHAR *)(void *)0;
        if (CALL(parent, 5, NAMEFN)(parent, 0x80028000u, &name) >= 0) {
            put(" parsing=");
            show_text(name);
            CoTaskMemFree(name);
        }
        DWORD found = 0;
        CALL(parent, 6, ATTRFN)(parent, 0xffffffffu, &found);
        line(" attributes", found);
        if (current != item) {
            CALL(current, 2, REFFN)(current);
        }
        current = parent;
    }
    if (current != item) {
        CALL(current, 2, REFFN)(current);
    }
}

static void *make(const char *label, const WCHAR *path, const GUID *iid) {
    void *item = (void *)0xccccccccu;
    SetLastError(MARK);
    HRESULT hr = SHCreateItemFromParsingName(path, NULL, iid, &item);
    put(label);
    put(" ");
    show("create", hr);
    if (hr < 0) {
        line(" null", item == NULL);
        return NULL;
    }
    return item;
}

static void describe(const char *label, const WCHAR *path) {
    void *item = make(label, path, &IID_ITEM);
    if (item == NULL) {
        return;
    }
    names(item);
    attributes(item);
    parents(item);
    line(" release", CALL(item, 2, REFFN)(item));
}

static void ask(void *item, const char *label, const GUID *iid) {
    void *got = (void *)0xccccccccu;
    SetLastError(MARK);
    HRESULT hr = CALL(item, 0, QIFN)(item, iid, &got);
    put(label);
    put(" same=");
    put(got == item ? "1" : "0");
    put(got == NULL ? " null " : " ");
    show("query", hr);
    if (hr >= 0) {
        line(" left", CALL(got, 2, REFFN)(got));
    }
}

static void bind(void *item, const char *label, const GUID *handler, const GUID *iid) {
    void *got = (void *)0xccccccccu;
    SetLastError(MARK);
    HRESULT hr = CALL(item, 3, BINDFN)(item, NULL, handler, iid, &got);
    put(label);
    put(got == NULL ? " null " : " ");
    show("bind", hr);
    if (hr >= 0) {
        line(" left", CALL(got, 2, REFFN)(got));
    }
}

static void compare(const char *label, void *item, void *other) {
    static const DWORD hints[] = {0, 0x80000000u, 0x10000000u, 0x20000000u};
    DWORD i;
    for (i = 0; i < 4; i++) {
        int order = 0x12345;
        SetLastError(MARK);
        HRESULT hr = CALL(item, 7, COMPAREFN)(item, other, hints[i], &order);
        put(label);
        put(" hint=");
        put_hex(hints[i]);
        put(" order=");
        put_hex((DWORD)order);
        put(" ");
        show("compare", hr);
    }
}

void entry(void) {
    static WCHAR path[300], other[300], third[300];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cwd_length = GetCurrentDirectoryW(260, cwd);
    join(path, L"\\Probe");
    CreateDirectoryW(path, NULL);
    join(path, L"\\Probe\\Inner");
    CreateDirectoryW(path, NULL);
    make_file(L"\\Probe\\File.Txt", 0);
    make_file(L"\\Probe\\data.zzq", 0);
    make_file(L"\\Probe\\plain", 0);
    make_file(L"\\Probe\\secret.txt", 3);

    join(path, L"\\Probe\\File.Txt");
    make("before", path, &IID_ITEM);
    show("init", CoInitialize(NULL));

    describe("file", path);
    join(path, L"\\PROBE\\FILE.TXT");
    describe("case", path);
    join(path, L"\\Probe");
    describe("folder", path);
    join(path, L"\\Probe\\data.zzq");
    describe("unknown", path);
    join(path, L"\\Probe\\plain");
    describe("plain", path);
    join(path, L"\\Probe\\secret.txt");
    describe("hidden", path);
    join(path, L"\\Probe\\Inner\\");
    describe("slash", path);
    join(path, L"/Probe/File.Txt");
    describe("forward", path);
    join(path, L"\\Probe\\.\\Inner\\..\\File.Txt");
    describe("dots", path);
    join(path, L"\\Probe\\File.Txt.");
    describe("trailing dot", path);
    describe("root", L"C:\\");
    describe("drive", L"C:");
    join(path, L"\\Probe\\nothing");
    make("missing", path, &IID_ITEM);
    join(path, L"\\Probe\\none\\x");
    make("missing deep", path, &IID_ITEM);
    join(path, L"\\Probe\\File.Txt\\x");
    make("under file", path, &IID_ITEM);
    join(path, L"\\Probe\\a*b");
    make("wild", path, &IID_ITEM);
    make("relative", L"Probe\\File.Txt", &IID_ITEM);
    make("name", L"File.Txt", &IID_ITEM);
    make("empty", L"", &IID_ITEM);
    make("null", NULL, &IID_ITEM);
    make("no drive", L"Q:\\x", &IID_ITEM);
    make("url", L"http://example.com/a", &IID_ITEM);
    describe("computer", L"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}");

    join(path, L"\\Probe\\File.Txt");
    void *unknown = make("as unknown", path, &IID_UNKNOWN);
    if (unknown != NULL) {
        line(" release", CALL(unknown, 2, REFFN)(unknown));
    }
    void *two = make("as item2", path, &IID_ITEM2);
    if (two != NULL) {
        line(" release", CALL(two, 2, REFFN)(two));
    }
    make("as data", path, &IID_DATAOBJECT);
    make("missing as data", L"Q:\\x", &IID_DATAOBJECT);

    void *file = make("first", path, &IID_ITEM);
    void *again = make("second", path, &IID_ITEM);
    join(other, L"\\Probe");
    void *folder = make("parent", other, &IID_ITEM);
    join(third, L"\\Probe\\data.zzq");
    void *data = make("sibling", third, &IID_ITEM);
    line("distinct", file != again);
    ask(file, "unknown", &IID_UNKNOWN);
    ask(file, "item", &IID_ITEM);
    ask(file, "item2", &IID_ITEM2);
    ask(file, "list", &IID_PERSISTLIST);
    ask(file, "data", &IID_DATAOBJECT);
    line("add", CALL(file, 1, REFFN)(file));
    line("drop", CALL(file, 2, REFFN)(file));
    bind(file, "file object", &BHID_OBJECT, &IID_FOLDER);
    bind(folder, "folder object", &BHID_OBJECT, &IID_FOLDER);
    bind(file, "file stream", &BHID_STREAM, &IID_STREAM);
    bind(folder, "folder stream", &BHID_STREAM, &IID_STREAM);
    compare("same", file, again);
    compare("self", file, file);
    compare("to parent", file, folder);
    compare("from parent", folder, file);
    compare("sibling", file, data);
    compare("sibling back", data, file);
    line("release", CALL(data, 2, REFFN)(data));
    line("release", CALL(folder, 2, REFFN)(folder));
    line("release", CALL(again, 2, REFFN)(again));
    line("release", CALL(file, 2, REFFN)(file));
    CoUninitialize();
    ExitProcess(42);
}
