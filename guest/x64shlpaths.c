/* x64 の shlwapi: パス・文字列の検索・共有のブロック・URL の関数。番地の答えは入力の初めからの位置で書く。 */
#include "row.h"

typedef unsigned short WCHAR;
typedef void *HANDLE_;
IMPORT char * WINAPI PathRemoveBackslashA(char *path);
IMPORT char * WINAPI PathAddBackslashA(char *path);
IMPORT char * WINAPI PathSkipRootA(char *path);
IMPORT char * WINAPI PathFindNextComponentA(char *path);
IMPORT char * WINAPI PathGetArgsA(char *path);
IMPORT BOOL WINAPI PathIsUNCA(char *path);
IMPORT BOOL WINAPI PathIsRootA(char *path);
IMPORT BOOL WINAPI PathStripToRootA(char *path);
IMPORT BOOL WINAPI PathUnquoteSpacesA(char *path);
IMPORT BOOL WINAPI PathIsFileSpecA(char *path);
IMPORT BOOL WINAPI PathIsUNCServerA(char *path);
IMPORT BOOL WINAPI PathIsUNCServerShareA(char *path);
IMPORT BOOL WINAPI PathQuoteSpacesA(char *path);
IMPORT BOOL WINAPI PathIsDirectoryA(char *path);
IMPORT BOOL WINAPI PathFileExistsA(char *path);
IMPORT BOOL WINAPI DeleteFileA(const char *path);
IMPORT void WINAPI PathRemoveBlanksA(char *path);
IMPORT void WINAPI PathRemoveArgsA(char *path);
IMPORT BOOL WINAPI PathAddExtensionA(char *path, const char *extension);
IMPORT BOOL WINAPI PathRenameExtensionA(char *path, const char *extension);
IMPORT long WINAPI UrlApplySchemeA(const char *url, char *out, DWORD *length, DWORD flags);
IMPORT long WINAPI UrlGetPartA(const char *url, char *out, DWORD *length, DWORD part, DWORD flags);
IMPORT long WINAPI SHStrDupA(const char *text, WCHAR **copy);
IMPORT WCHAR * WINAPI PathRemoveBackslashW(WCHAR *path);
IMPORT WCHAR * WINAPI PathAddBackslashW(WCHAR *path);
IMPORT WCHAR * WINAPI PathSkipRootW(WCHAR *path);
IMPORT WCHAR * WINAPI PathFindNextComponentW(WCHAR *path);
IMPORT WCHAR * WINAPI PathGetArgsW(WCHAR *path);
IMPORT BOOL WINAPI PathIsUNCW(WCHAR *path);
IMPORT BOOL WINAPI PathIsRootW(WCHAR *path);
IMPORT BOOL WINAPI PathStripToRootW(WCHAR *path);
IMPORT BOOL WINAPI PathUnquoteSpacesW(WCHAR *path);
IMPORT BOOL WINAPI PathIsFileSpecW(WCHAR *path);
IMPORT BOOL WINAPI PathIsUNCServerW(WCHAR *path);
IMPORT BOOL WINAPI PathIsUNCServerShareW(WCHAR *path);
IMPORT BOOL WINAPI PathQuoteSpacesW(WCHAR *path);
IMPORT BOOL WINAPI PathIsDirectoryW(WCHAR *path);
IMPORT BOOL WINAPI PathFileExistsW(WCHAR *path);
IMPORT void WINAPI PathRemoveBlanksW(WCHAR *path);
IMPORT void WINAPI PathRemoveArgsW(WCHAR *path);
IMPORT BOOL WINAPI PathAddExtensionW(WCHAR *path, const WCHAR *extension);
IMPORT BOOL WINAPI PathRenameExtensionW(WCHAR *path, const WCHAR *extension);
IMPORT long WINAPI UrlApplySchemeW(const WCHAR *url, WCHAR *out, DWORD *length, DWORD flags);
IMPORT long WINAPI UrlGetPartW(const WCHAR *url, WCHAR *out, DWORD *length, DWORD part, DWORD flags);
IMPORT long WINAPI SHStrDupW(const WCHAR *text, WCHAR **copy);
IMPORT char * WINAPI StrStrA(const char *text, const char *search);
IMPORT WCHAR * WINAPI StrStrW(const WCHAR *text, const WCHAR *search);
IMPORT char * WINAPI StrStrIA(const char *text, const char *search);
IMPORT WCHAR * WINAPI StrStrIW(const WCHAR *text, const WCHAR *search);
IMPORT char * WINAPI StrRStrIA(const char *first, const char *last, const char *search);
IMPORT WCHAR * WINAPI StrRStrIW(const WCHAR *first, const WCHAR *last, const WCHAR *search);
IMPORT BOOL WINAPI PathRemoveFileSpecA(char *path);
IMPORT char * WINAPI PathFindFileNameA(char *path);
IMPORT char * WINAPI PathFindExtensionA(char *path);
IMPORT void WINAPI PathStripPathA(char *path);
IMPORT BOOL WINAPI PathIsRelativeA(const char *path);
IMPORT int WINAPI PathGetDriveNumberA(const char *path);
IMPORT void WINAPI PathRemoveExtensionA(char *path);
IMPORT BOOL WINAPI PathCanonicalizeA(char *out, const char *path);
IMPORT char * WINAPI PathCombineA(char *out, const char *folder, const char *file);
IMPORT BOOL WINAPI PathAppendA(char *path, const char *more);
IMPORT long WINAPI SHAutoComplete(void *window, DWORD flags);
IMPORT HANDLE_ WINAPI SHAllocShared(const void *data, DWORD size, DWORD process);
IMPORT void * WINAPI SHLockShared(HANDLE_ shared, DWORD process);
IMPORT BOOL WINAPI SHUnlockShared(void *data);
IMPORT BOOL WINAPI SHFreeShared(HANDLE_ shared, DWORD process);
IMPORT BOOL WINAPI IsOS(DWORD kind);
typedef long(WINAPI *GetVersion)(DWORD *info);
typedef long long(WINAPI *Procedure)(void *window, unsigned message, unsigned long long wparam, long long lparam);
typedef struct {
    unsigned style;
    Procedure proc;
    int class_extra, window_extra;
    void *instance, *icon, *cursor, *background;
    const char *menu, *class_name;
} WNDCLASSA;
IMPORT unsigned short WINAPI RegisterClassA(const WNDCLASSA *cls);
IMPORT long long WINAPI DefWindowProcA(void *window, unsigned message, unsigned long long wparam, long long lparam);
IMPORT void *WINAPI CreateWindowExA(DWORD extended, const char *class_name, const char *title, DWORD style, int x, int y, int width, int height, void *parent, void *menu, void *instance, void *param);
IMPORT void *WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(void *module, const char *name);
IMPORT int WINAPI SHSearchMapInt(const int *keys, const int *values, int count, int key);
IMPORT DWORD WINAPI GetCurrentProcessId(void);

static char path[300];
static WCHAR wide_path[300];
static char out_text[300];
static WCHAR wide_out[300];

static const char *const PATHS[] = {"C:\\dir\\sub\\file.txt", "\\\\server\\share\\x", "\\\\server", "dir\\name.tar.gz args -x", "  \"C:\\a b\"  ", "C:\\", "file", ""};

static void fill(const char *text) {
    int i;
    for (i = 0; i < 299; i++) {
        path[i] = 0;
        wide_path[i] = 0;
    }
    for (i = 0; text[i] != 0; i++) {
        path[i] = text[i];
        wide_path[i] = (WCHAR)text[i];
    }
}

static void add_narrow(const char *text) {
    add('[');
    add_text(text);
    add(']');
}

static void add_wide(const WCHAR *text) {
    add('[');
    while (*text != 0) {
        add((char)*text++);
    }
    add(']');
}

static void answer(const char *name, DWORD value) {
    add_text(name);
    add('=');
    add_number(value);
    add(' ');
}

static DWORD position(const void *at, const void *base, DWORD unit) {
    return at == 0 ? 0xFFFFFFFFu : (DWORD)(((const char *)at - (const char *)base) / unit);
}

/* 呼び出しのたびに道筋を作り直し、答え・最後のエラー・書き換えた道筋を書く。 */
#define ASK(name, value, shown)          \
    do {                                 \
        DWORD value_;                    \
        fill(text);                      \
        SetLastError(MARK);              \
        value_ = (DWORD)(value);         \
        add_error(GetLastError());       \
        answer(name, value_);            \
        shown;                           \
        finish();                        \
    } while (0)
#define CALL(name, call, shown)          \
    do {                                 \
        fill(text);                      \
        SetLastError(MARK);              \
        call;                            \
        add_error(GetLastError());       \
        answer(name, 0);                 \
        shown;                           \
        finish();                        \
    } while (0)
#define NARROW add_narrow(path)
#define WIDE add_wide(wide_path)

static const WCHAR BAK_EXTENSION[] = {'.', 'b', 'a', 'k', 0};

static void paths(const char *text) {
    ASK("PathRemoveBackslashA", position(PathRemoveBackslashA(path), path, 1), NARROW);
    ASK("PathAddBackslashA", position(PathAddBackslashA(path), path, 1), NARROW);
    ASK("PathSkipRootA", position(PathSkipRootA(path), path, 1), NARROW);
    ASK("PathFindNextComponentA", position(PathFindNextComponentA(path), path, 1), NARROW);
    ASK("PathGetArgsA", position(PathGetArgsA(path), path, 1), NARROW);
    ASK("PathIsUNCA", PathIsUNCA(path), NARROW);
    ASK("PathIsRootA", PathIsRootA(path), NARROW);
    ASK("PathStripToRootA", PathStripToRootA(path), NARROW);
    ASK("PathUnquoteSpacesA", PathUnquoteSpacesA(path), NARROW);
    ASK("PathIsFileSpecA", PathIsFileSpecA(path), NARROW);
    ASK("PathIsUNCServerA", PathIsUNCServerA(path), NARROW);
    ASK("PathIsUNCServerShareA", PathIsUNCServerShareA(path), NARROW);
    ASK("PathQuoteSpacesA", PathQuoteSpacesA(path), NARROW);
    if (text[0] != '\\') {
        ASK("PathIsDirectoryA", PathIsDirectoryA(path), NARROW);
    }
    if (text[0] != '\\') {
        ASK("PathFileExistsA", PathFileExistsA(path), NARROW);
    }
    CALL("PathRemoveBlanksA", PathRemoveBlanksA(path), NARROW);
    CALL("PathRemoveArgsA", PathRemoveArgsA(path), NARROW);
    ASK("PathAddExtensionA", PathAddExtensionA(path, ".bak"), NARROW);
    ASK("PathRenameExtensionA", PathRenameExtensionA(path, ".bak"), NARROW);
    ASK("PathRemoveBackslashW", position(PathRemoveBackslashW(wide_path), wide_path, 2), WIDE);
    ASK("PathAddBackslashW", position(PathAddBackslashW(wide_path), wide_path, 2), WIDE);
    ASK("PathSkipRootW", position(PathSkipRootW(wide_path), wide_path, 2), WIDE);
    ASK("PathFindNextComponentW", position(PathFindNextComponentW(wide_path), wide_path, 2), WIDE);
    ASK("PathGetArgsW", position(PathGetArgsW(wide_path), wide_path, 2), WIDE);
    ASK("PathIsUNCW", PathIsUNCW(wide_path), WIDE);
    ASK("PathIsRootW", PathIsRootW(wide_path), WIDE);
    ASK("PathStripToRootW", PathStripToRootW(wide_path), WIDE);
    ASK("PathUnquoteSpacesW", PathUnquoteSpacesW(wide_path), WIDE);
    ASK("PathIsFileSpecW", PathIsFileSpecW(wide_path), WIDE);
    ASK("PathIsUNCServerW", PathIsUNCServerW(wide_path), WIDE);
    ASK("PathIsUNCServerShareW", PathIsUNCServerShareW(wide_path), WIDE);
    ASK("PathQuoteSpacesW", PathQuoteSpacesW(wide_path), WIDE);
    if (text[0] != '\\') {
        ASK("PathIsDirectoryW", PathIsDirectoryW(wide_path), WIDE);
    }
    if (text[0] != '\\') {
        ASK("PathFileExistsW", PathFileExistsW(wide_path), WIDE);
    }
    CALL("PathRemoveBlanksW", PathRemoveBlanksW(wide_path), WIDE);
    CALL("PathRemoveArgsW", PathRemoveArgsW(wide_path), WIDE);
    ASK("PathAddExtensionW", PathAddExtensionW(wide_path, BAK_EXTENSION), WIDE);
    ASK("PathRenameExtensionW", PathRenameExtensionW(wide_path, BAK_EXTENSION), WIDE);
    ASK("PathRemoveFileSpecA", PathRemoveFileSpecA(path), NARROW);
    ASK("PathFindFileNameA", position(PathFindFileNameA(path), path, 1), NARROW);
    ASK("PathFindExtensionA", position(PathFindExtensionA(path), path, 1), NARROW);
    CALL("PathStripPathA", PathStripPathA(path), NARROW);
    ASK("PathIsRelativeA", PathIsRelativeA(path), NARROW);
    ASK("PathGetDriveNumberA", PathGetDriveNumberA(path), NARROW);
    CALL("PathRemoveExtensionA", PathRemoveExtensionA(path), NARROW);
    ASK("PathCanonicalizeA", PathCanonicalizeA(out_text, path), add_narrow(out_text));
    ASK("PathCombineA", position(PathCombineA(out_text, "C:\\base", path), out_text, 1), add_narrow(out_text));
    ASK("PathAppendA", PathAppendA(path, "more"), NARROW);
}

static void searches(void) {
    static const char text[] = "abcABCabc";
    static const WCHAR wide[] = {'a', 'b', 'c', 'A', 'B', 'C', 'a', 'b', 'c', 0};
    static const WCHAR search[] = {'B', 'C', 0};
    answer("StrStrA", position(StrStrA(text, "BC"), text, 1));
    answer("StrStrIA", position(StrStrIA(text, "BC"), text, 1));
    answer("StrRStrIA", position(StrRStrIA(text, 0, "BC"), text, 1));
    answer("StrStrW", position(StrStrW(wide, search), wide, 2));
    answer("StrStrIW", position(StrStrIW(wide, search), wide, 2));
    answer("StrRStrIW", position(StrRStrIW(wide, wide + 5, search), wide, 2));
    answer("StrStrA.none", position(StrStrA(text, "x"), text, 1));
    finish();
}

static void copies(void) {
    static const WCHAR wide[] = {'c', 'o', 'p', 'y', 0};
    WCHAR *copy = 0;
    answer("SHStrDupA", (DWORD)SHStrDupA("copy", &copy));
    add_wide(copy);
    copy = 0;
    answer("SHStrDupW", (DWORD)SHStrDupW(wide, &copy));
    add_wide(copy);
    answer("SHStrDupA.null", (DWORD)SHStrDupA(0, &copy));
    answer("cleared", copy == 0);
    finish();
}

static void shared(void) {
    DWORD self = GetCurrentProcessId();
    HANDLE_ handle = SHAllocShared("data", 5, self);
    char *locked = SHLockShared(handle, self);
    answer("made", handle != 0);
    add_narrow(locked);
    answer("SHUnlockShared", (DWORD)SHUnlockShared(locked));
    answer("SHFreeShared", (DWORD)SHFreeShared(handle, self));
    finish();
}

static long long WINAPI procedure(void *window, unsigned message, unsigned long long wparam, long long lparam) {
    return DefWindowProcA(window, message, wparam, lparam);
}

static void others(void) {
    static const int keys[] = {3, 7, 11};
    static const int values[] = {30, 70, 110};
    static const WCHAR url[] = {'h', 't', 't', 'p', ':', '/', '/', 'u', '@', 'h', 'o', 's', 't', ':', '8', '0', '/', 'p', '?', 'q', 0};
    static const WCHAR bare[] = {'w', 'w', 'w', '.', 'e', 'x', 'a', 'm', 'p', 'l', 'e', '.', 'c', 'o', 'm', 0};
    DWORD info[5] = {20, 0, 0, 0, 0};
    DWORD length;
    static WNDCLASSA cls;
    void *parent;
    cls.proc = procedure;
    cls.class_name = "sakeshl";
    answer("SHSearchMapInt", (DWORD)SHSearchMapInt(keys, values, 3, 7));
    answer("IsOS", (DWORD)IsOS(1));
    answer("DllGetVersion", (DWORD)((GetVersion)GetProcAddress(LoadLibraryA("shlwapi.dll"), "DllGetVersion"))(info));
    answer("major", info[1]);
    answer("RegisterClassA", RegisterClassA(&cls) != 0);
    parent = CreateWindowExA(0, "sakeshl", "", 0, 0, 0, 100, 20, 0, 0, 0, 0);
    answer("SHAutoComplete", (DWORD)SHAutoComplete(CreateWindowExA(0, "EDIT", "", 0x40000000u, 0, 0, 100, 20, parent, 0, 0, 0), 0x10));
    finish();
    length = 300;
    answer("UrlApplySchemeA", (DWORD)UrlApplySchemeA("www.example.com", out_text, &length, 1));
    answer("length", length);
    add_narrow(out_text);
    length = 300;
    answer("UrlApplySchemeW", (DWORD)UrlApplySchemeW(bare, wide_out, &length, 1));
    add_wide(wide_out);
    finish();
    length = 300;
    answer("UrlGetPartA", (DWORD)UrlGetPartA("http://u@host:80/p?q", out_text, &length, 2, 0));
    add_narrow(out_text);
    length = 300;
    answer("UrlGetPartW", (DWORD)UrlGetPartW(url, wide_out, &length, 2, 0));
    add_wide(wide_out);
    finish();
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* "file" の有無を問う。CI は全てのゲストを一つのディレクトリで動かすので、前のゲストが残した同じ名前を消す。 */
    DeleteFileA("file");
    for (i = 0; i < sizeof(PATHS) / sizeof(PATHS[0]); i++) {
        paths(PATHS[i]);
    }
    searches();
    copies();
    shared();
    others();
    ExitProcess(42);
}
