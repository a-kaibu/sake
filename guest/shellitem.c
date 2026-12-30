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
IMPORT BOOL WINAPI SetCurrentDirectoryW(const WCHAR *path);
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

static int ends(const char *text, DWORD used, const char *tail) {
    DWORD n = length(tail), i;
    for (i = 0; i < n; i++) {
        if (n > used || text[used - n + i] != tail[i]) {
            return 0;
        }
    }
    return 1;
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
    if (used >= 8 && ends(narrow, used, "\\Desktop")) {
        put("[<desktop>]");
        return;
    }
    if (used >= 8 && narrow[0] == 'f' && narrow[4] == ':') {
        DWORD from = used;
        while (from > 6 && !(narrow[from] == '/' && lower(narrow[from + 1]) == 'p' && lower(narrow[from + 2]) == 'r')) {
            from--;
        }
        if (from > 6) {
            put("[file:///<cwd>");
            put(narrow + from);
            put("]");
            return;
        }
    }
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
                              0x80068000u, 0x8007c001u, 0x80080001u, 0x80094001u};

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
        line(" found", found);
    }
}

static int is_cwd(const WCHAR *path) {
    DWORD i = 0;
    while (i < cwd_length && path[i] != 0 && lower(path[i]) == lower(cwd[i])) {
        i++;
    }
    return i == cwd_length && path[i] == 0;
}

/* 親を、作業ディレクトリまで (その外の道筋なら初めの親の無い所まで) たどる。 */
static void parents(void *item) {
    void *current = item;
    DWORD depth;
    int stop = 0;
    for (depth = 0; depth < 6 && !stop; depth++) {
        void *parent = (void *)0xccccccccu;
        SetLastError(MARK);
        HRESULT hr = CALL(current, 4, PARENTFN)(current, &parent);
        put(" parent hr=");
        put_hex((DWORD)hr);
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
            stop = is_cwd(name);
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

/* `all` が 0 なら道筋の順の比べ方だけを問う (違う項目の他の順は測っていない)。 */
static void compare(const char *label, void *item, void *other, int all) {
    static const DWORD hints[] = {0, 0x80000000u, 0x10000000u, 0x20000000u};
    DWORD i;
    for (i = all ? 0 : 3; i < 4; i++) {
        int order = 0x12345;
        SetLastError(MARK);
        HRESULT hr = CALL(item, 7, COMPAREFN)(item, other, hints[i], &order);
        put(label);
        put(" hint=");
        put_hex(hints[i]);
        put(" order=");
        put_hex((DWORD)order);
        line(" compare", (DWORD)hr);
    }
}


/* 表示名が拡張子を隠すか。 */
static void shown(const WCHAR *tail) {
    static WCHAR path[300];
    join(path, tail);
    make_file(tail, 0);
    void *item = (void *)0;
    if (SHCreateItemFromParsingName(path, NULL, &IID_ITEM, &item) < 0) {
        put("no item\r\n");
        return;
    }
    WCHAR *name = (WCHAR *)(void *)0;
    if (CALL(item, 5, NAMEFN)(item, 0, &name) >= 0) {
        put("shown ");
        show_text(name);
        CoTaskMemFree(name);
        DWORD found = 0;
        CALL(item, 6, ATTRFN)(item, 0xffffffffu, &found);
        line(" attributes", found);
    }
    CALL(item, 2, REFFN)(item);
}

static const WCHAR *const TYPES[] = {
    L"\\Probe\\Types\\a.txt",  L"\\Probe\\Types\\a.log",  L"\\Probe\\Types\\a.ini", L"\\Probe\\Types\\a.inf",
    L"\\Probe\\Types\\a.dat",  L"\\Probe\\Types\\a.bin",  L"\\Probe\\Types\\a.tmp", L"\\Probe\\Types\\a.bak",
    L"\\Probe\\Types\\a.cfg",  L"\\Probe\\Types\\a.xml",  L"\\Probe\\Types\\a.json", L"\\Probe\\Types\\a.csv",
    L"\\Probe\\Types\\a.htm",  L"\\Probe\\Types\\a.html", L"\\Probe\\Types\\a.url", L"\\Probe\\Types\\a.lnk",
    L"\\Probe\\Types\\a.exe",  L"\\Probe\\Types\\a.dll",  L"\\Probe\\Types\\a.sys", L"\\Probe\\Types\\a.bat",
    L"\\Probe\\Types\\a.cmd",  L"\\Probe\\Types\\a.com",  L"\\Probe\\Types\\a.reg", L"\\Probe\\Types\\a.bmp",
    L"\\Probe\\Types\\a.png",  L"\\Probe\\Types\\a.jpg",  L"\\Probe\\Types\\a.jpeg", L"\\Probe\\Types\\a.gif",
    L"\\Probe\\Types\\a.ico",  L"\\Probe\\Types\\a.tif",  L"\\Probe\\Types\\a.wav", L"\\Probe\\Types\\a.mp3",
    L"\\Probe\\Types\\a.ogg",  L"\\Probe\\Types\\a.mid",  L"\\Probe\\Types\\a.avi", L"\\Probe\\Types\\a.mpg",
    L"\\Probe\\Types\\a.mp4",  L"\\Probe\\Types\\a.wmv",  L"\\Probe\\Types\\a.zip", L"\\Probe\\Types\\a.cab",
    L"\\Probe\\Types\\a.pdf",  L"\\Probe\\Types\\a.rtf",  L"\\Probe\\Types\\a.doc", L"\\Probe\\Types\\a.sav",
    L"\\Probe\\Types\\a.b.txt", L"\\Probe\\Types\\.txt",  L"\\Probe\\Types\\.hidden", L"\\Probe\\Types\\a.TXT",
    L"\\Probe\\Types\\a.chm",
    L"\\Probe\\Types\\a.hlp",
    L"\\Probe\\Types\\a.ttf",
    L"\\Probe\\Types\\a.otf",
    L"\\Probe\\Types\\a.ttc",
    L"\\Probe\\Types\\a.fon",
    L"\\Probe\\Types\\a.msi",
    L"\\Probe\\Types\\a.msp",
    L"\\Probe\\Types\\a.scr",
    L"\\Probe\\Types\\a.cpl",
    L"\\Probe\\Types\\a.ocx",
    L"\\Probe\\Types\\a.drv",
    L"\\Probe\\Types\\a.js",
    L"\\Probe\\Types\\a.vbs",
    L"\\Probe\\Types\\a.wsf",
    L"\\Probe\\Types\\a.ps1",
    L"\\Probe\\Types\\a.py",
    L"\\Probe\\Types\\a.c",
    L"\\Probe\\Types\\a.h",
    L"\\Probe\\Types\\a.cpp",
    L"\\Probe\\Types\\a.md",
    L"\\Probe\\Types\\a.yml",
    L"\\Probe\\Types\\a.7z",
    L"\\Probe\\Types\\a.rar",
    L"\\Probe\\Types\\a.gz",
    L"\\Probe\\Types\\a.tar",
    L"\\Probe\\Types\\a.iso",
    L"\\Probe\\Types\\a.img",
    L"\\Probe\\Types\\a.vhd",
    L"\\Probe\\Types\\a.theme",
    L"\\Probe\\Types\\a.cur",
    L"\\Probe\\Types\\a.ani",
    L"\\Probe\\Types\\a.wma",
    L"\\Probe\\Types\\a.flac",
    L"\\Probe\\Types\\a.m4a",
    L"\\Probe\\Types\\a.mkv",
    L"\\Probe\\Types\\a.mov",
    L"\\Probe\\Types\\a.webm",
    L"\\Probe\\Types\\a.webp",
    L"\\Probe\\Types\\a.heic",
    L"\\Probe\\Types\\a.svg",
    L"\\Probe\\Types\\a.css",
    L"\\Probe\\Types\\a.msc",
    L"\\Probe\\Types\\a.pif",
    L"\\Probe\\Types\\a.evtx",
    L"\\Probe\\Types\\a.dmp",
    L"\\Probe\\Types\\a.nfo",
    L"\\Probe\\Types\\a.mht",
    L"\\Probe\\Types\\a.xps",
    L"\\Probe\\Types\\a.odt",
    L"\\Probe\\Types\\a.docx",
    L"\\Probe\\Types\\a.xlsx",
    L"\\Probe\\Types\\a.xls",
    L"\\Probe\\Types\\a.ppt",
    L"\\Probe\\Types\\a.dib",
    L"\\Probe\\Types\\a.jfif",
    L"\\Probe\\Types\\a.emf",
    L"\\Probe\\Types\\a.wmf",
    L"\\Probe\\Types\\a.cat",
    L"\\Probe\\Types\\a.cer",
    L"\\Probe\\Types\\a.crt",
    L"\\Probe\\Types\\a.pfx",
    L"\\Probe\\Types\\a.tlb",
    L"\\Probe\\Types\\a.lib",
    L"\\Probe\\Types\\a.obj",
    L"\\Probe\\Types\\a.pdb",
    L"\\Probe\\Types\\a.manifest",
    L"\\Probe\\Types\\a.mui",
    L"\\Probe\\Types\\a.nls",
    L"\\Probe\\Types\\a.gmz",
    L"\\Probe\\Types\\a.dll2",
};

static void more(void) {
    static WCHAR path[300], other[300];
    DWORD i;
    join(path, L"\\Probe\\Types");
    CreateDirectoryW(path, NULL);
    for (i = 0; i < sizeof TYPES / sizeof TYPES[0]; i++) {
        shown(TYPES[i]);
    }
    join(path, L"\\Probe\\dir.txt");
    CreateDirectoryW(path, NULL);
    describe("dotted folder", path);
    make_file(L"\\Probe\\readonly.txt", 1);
    make_file(L"\\Probe\\hide.txt", 2);
    make_file(L"\\Probe\\system.txt", 4);
    join(path, L"\\Probe\\readonly.txt");
    describe("readonly", path);
    join(path, L"\\Probe\\hide.txt");
    describe("hide", path);
    join(path, L"\\Probe\\system.txt");
    describe("system", path);
    describe("empty item", L"");
    static const WCHAR *const FOLDERS[] = {L"\\Probe\\Zed", L"\\Probe\\Zed\\y", L"\\Probe\\abd", L"\\Probe\\Attr", L"\\Probe\\Attr\\ro", L"\\Probe\\Attr\\hid", L"\\Probe\\Attr\\sys", L"\\Probe\\Attr\\z.zip", L"\\Probe\\Attr\\full", L"\\Probe\\Attr\\full\\sub"};
    for (i = 0; i < sizeof FOLDERS / sizeof FOLDERS[0]; i++) {
        join(path, FOLDERS[i]);
        CreateDirectoryW(path, NULL);
    }
    join(path, L"\\Probe\\Attr\\ro");
    SetFileAttributesW(path, 1);
    join(path, L"\\Probe\\Attr\\hid");
    SetFileAttributesW(path, 2);
    join(path, L"\\Probe\\Attr\\sys");
    SetFileAttributesW(path, 4);
    join(path, L"\\Probe\\Attr\\ro");
    describe("attr ro", path);
    join(path, L"\\Probe\\Attr\\hid");
    describe("attr hid", path);
    join(path, L"\\Probe\\Attr\\sys");
    describe("attr sys", path);
    join(path, L"\\Probe\\Attr\\z.zip");
    describe("attr z.zip", path);
    join(path, L"\\Probe\\Attr\\full");
    describe("attr full", path);
    join(path, L"\\Probe\\Attr");
    describe("attr parent", path);
    make_file(L"\\Probe\\Inner\\deep.txt", 0);
    make_file(L"\\Probe\\a2", 0);
    make_file(L"\\Probe\\a10", 0);
    make_file(L"\\Probe\\B1", 0);
    make_file(L"\\Probe\\a1.txt", 0);
    make_file(L"\\Probe\\a01.txt", 0);
    make_file(L"\\Probe\\A3.txt", 0);
    make_file(L"\\Probe\\a3b.txt", 0);
    make_file(L"\\Probe\\a_3.txt", 0);
    make_file(L"\\Probe\\a-3.txt", 0);
    make_file(L"\\Probe\\a 3.txt", 0);
    make_file(L"\\Probe\\ab.txt", 0);
    make_file(L"\\Probe\\abc", 0);
    make_file(L"\\Probe\\file10", 0);
    make_file(L"\\Probe\\file9", 0);
    make_file(L"\\Probe\\file009", 0);
    make_file(L"\\Probe\\z", 0);
    make_file(L"\\Probe\\1", 0);
    make_file(L"\\Probe\\10", 0);
    make_file(L"\\Probe\\2", 0);
    make_file(L"\\Probe\\Zed\\x", 0);
    make_file(L"\\Probe\\Zed\\y\\z", 0);
    make_file(L"\\Probe\\abd\\a", 0);
    make_file(L"\\Probe\\abd\\b2", 0);
    make_file(L"\\Probe\\abd\\b10", 0);
    static const WCHAR *const PAIRS[][2] = {
        {L"\\Probe\\Inner", L"\\Probe\\File.Txt"}, {L"\\Probe\\Inner", L"\\Probe\\Types"}, {L"\\Probe\\File.Txt", L"\\PROBE\\file.txt"}, {L"\\Probe\\Inner\\deep.txt", L"\\Probe\\File.Txt"},
        {L"\\Probe\\Inner\\deep.txt", L"\\Probe\\Types"}, {L"\\Probe\\Types\\a.txt", L"\\Probe\\Types\\a.log"},
        {L"\\Probe\\a2", L"\\Probe\\a10"},
        {L"\\Probe\\a1.txt", L"\\Probe\\a01.txt"},
        {L"\\Probe\\a1.txt", L"\\Probe\\a2"},
        {L"\\Probe\\A3.txt", L"\\Probe\\a3b.txt"},
        {L"\\Probe\\a_3.txt", L"\\Probe\\a-3.txt"},
        {L"\\Probe\\a 3.txt", L"\\Probe\\a3b.txt"},
        {L"\\Probe\\ab.txt", L"\\Probe\\abc"},
        {L"\\Probe\\file10", L"\\Probe\\file9"},
        {L"\\Probe\\file9", L"\\Probe\\file009"},
        {L"\\Probe\\z", L"\\Probe\\1"},
        {L"\\Probe\\10", L"\\Probe\\2"},
        {L"\\Probe\\Zed", L"\\Probe\\z"},
        {L"\\Probe\\Zed\\x", L"\\Probe\\z"},
        {L"\\Probe\\Zed\\y\\z", L"\\Probe\\a2"},
        {L"\\Probe\\Zed\\y\\z", L"\\Probe\\abd\\a"},
        {L"\\Probe\\Zed\\y", L"\\Probe\\abd\\a"},
        {L"\\Probe\\abd\\b2", L"\\Probe\\abd\\b10"},
        {L"\\Probe\\abd", L"\\Probe\\Zed\\y\\z"},
        {L"\\Probe\\abd", L"\\Probe\\abd\\a"},
        {L"\\Probe\\Inner", L"\\Probe\\a2"},
        {L"\\Probe\\a-3.txt", L"\\Probe\\ab.txt"},
        {L"\\Probe\\a_3.txt", L"\\Probe\\ab.txt"},
        {L"\\Probe\\a 3.txt", L"\\Probe\\a-3.txt"},
    };
    for (i = 0; i < sizeof PAIRS / sizeof PAIRS[0]; i++) {
        join(path, PAIRS[i][0]);
        join(other, PAIRS[i][1]);
        void *left = make("left", PAIRS[i][0][0] == 0 ? L"" : path, &IID_ITEM);
        void *right = make("right", other, &IID_ITEM);
        if (left != NULL && right != NULL) {
            compare("pair", left, right, i == 2);
            CALL(left, 2, REFFN)(left);
            CALL(right, 2, REFFN)(right);
        }
    }
}

void entry(void) {
    static WCHAR path[300], other[300], third[300];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* 属性はドライブによって変わり、親の名前は作業ディレクトリで変わるので、固定のドライブ C: の決まったディレクトリで測る。 */
    CreateDirectoryW(L"C:\\ItemRoot", NULL);
    SetCurrentDirectoryW(L"C:\\ItemRoot");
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
    describe("computer", L"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}");

    join(path, L"\\Probe\\File.Txt");
    void *unknown = make("as unknown", path, &IID_UNKNOWN);
    if (unknown != NULL) {
        line(" release", CALL(unknown, 2, REFFN)(unknown));
    }
    make("as data", path, &IID_DATAOBJECT);

    void *file = make("first", path, &IID_ITEM);
    void *again = make("second", path, &IID_ITEM);
    join(other, L"\\Probe");
    void *folder = make("parent", other, &IID_ITEM);
    join(third, L"\\Probe\\data.zzq");
    void *data = make("sibling", third, &IID_ITEM);
    line("distinct", file != again);
    ask(file, "unknown", &IID_UNKNOWN);
    ask(file, "item", &IID_ITEM);
    ask(file, "data", &IID_DATAOBJECT);
    line("add", CALL(file, 1, REFFN)(file));
    line("drop", CALL(file, 2, REFFN)(file));
    bind(file, "file object", &BHID_OBJECT, &IID_FOLDER);
    bind(folder, "folder stream", &BHID_STREAM, &IID_STREAM);
    compare("same", file, again, 1);
    compare("self", file, file, 1);
    compare("to parent", file, folder, 0);
    compare("from parent", folder, file, 0);
    compare("sibling", file, data, 0);
    compare("sibling back", data, file, 0);
    line("release", CALL(data, 2, REFFN)(data));
    line("release", CALL(folder, 2, REFFN)(folder));
    line("release", CALL(again, 2, REFFN)(again));
    line("release", CALL(file, 2, REFFN)(file));
    more();
    CoUninitialize();
    ExitProcess(42);
}
