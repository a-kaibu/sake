/*
 * x64 の ILCreateFromPathW・SHParseDisplayName・SHCreateItemFromParsingName と IShellItem の全ての方法。番地の出力先は 0xDD で埋め、
 * 上の 4 バイトを書いたかを出す。番地そのものは出さない。
 */
#include "out.h"

typedef unsigned short WCHAR;
IMPORT DWORD WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoTaskMemFree(void *memory);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *path, void *security);
IMPORT BOOL WINAPI RemoveDirectoryW(const WCHAR *path);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *path);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *path, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE model);
IMPORT void *WINAPI ILCreateFromPathW(const WCHAR *path);
IMPORT void WINAPI ILFree(void *list);
IMPORT DWORD WINAPI SHParseDisplayName(const WCHAR *name, void *context, void **list, DWORD mask, DWORD *attributes);
IMPORT BOOL WINAPI SHGetPathFromIDListW(const void *list, WCHAR *path);
IMPORT DWORD WINAPI SHCreateItemFromParsingName(const WCHAR *name, void *context, const void *iid, void **item);

static const unsigned char IID_ITEM[16] = {0x1e, 0x6d, 0x82, 0x43, 0x18, 0xe7, 0xee, 0x42, 0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe};
static const unsigned char IID_UNKNOWN[16] = {0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46};
static const unsigned char IID_DATA[16] = {0x0e, 0x01, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46};
static const unsigned char IID_STREAM[16] = {0x0c, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46};
static const unsigned char IID_FOLDER[16] = {0xe6, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46};
static const unsigned char BHID_OBJECT[16] = {0x24, 0xe2, 0x81, 0x39, 0x59, 0xf5, 0xd3, 0x11, 0x8e, 0x3a, 0x00, 0xc0, 0x4f, 0x68, 0x37, 0xd5};
static const unsigned char BHID_STREAM[16] = {0xab, 0xb3, 0xeb, 0x1c, 0x10, 0x7c, 0x9a, 0x49, 0xa4, 0x17, 0x92, 0xca, 0x16, 0xc4, 0xcb, 0x83};

#define VT(object) (*(void ***)(object))
typedef DWORD(WINAPI *QI)(void *, const void *, void **);
typedef DWORD(WINAPI *COUNT)(void *);
typedef DWORD(WINAPI *BIND)(void *, void *, const void *, const void *, void **);
typedef DWORD(WINAPI *PARENT)(void *, void **);
typedef DWORD(WINAPI *NAME)(void *, DWORD, WCHAR **);
typedef DWORD(WINAPI *ATTR)(void *, DWORD, DWORD *);
typedef DWORD(WINAPI *COMPARE)(void *, void *, DWORD, int *);

static unsigned long long slot;

static void **fresh(void) {
    slot = 0xddddddddddddddddull;
    SetLastError(1234);
    return (void **)&slot;
}

/* 答え、最後のエラー、出力先が NULL か、上の 4 バイトが残ったか。 */
static void pointed(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put(slot == 0 ? " null" : (slot == 0xddddddddddddddddull ? " kept" : " set"));
    put(" high_untouched=");
    put_hex((DWORD)(slot >> 32) == 0xddddddddu);
    put("\r\n");
}

static void wide(const WCHAR *text) {
    char one[2] = {0, 0};
    DWORD i, length = 0;
    const WCHAR *from = text;
    while (text[length] != 0) {
        length++;
    }
    /* 現在のディレクトリは実行する所で違うので、最後の区切りから後だけを出す。 */
    for (i = 0; i < length; i++) {
        if (text[i] == '\\' && i + 1 < length) {
            from = text + i + 1;
        }
    }
    put(" ");
    for (; *from != 0; from++) {
        one[0] = (char)*from;
        put(one);
    }
    put("\r\n");
}

static void item(const char *title, void *made, const void *handler, const void *wanted) {
    static const DWORD FORMS[] = {0, 0x80018001u, 0x80028000u, 0x80058000u};
    DWORD i, result, found;
    int order;
    void *parent, *unknown;
    WCHAR *text;
    put("== ");
    put(title);
    put("\r\n");
    for (i = 0; i < sizeof FORMS / sizeof FORMS[0]; i++) {
        result = ((NAME)VT(made)[5])(made, FORMS[i], (WCHAR **)fresh());
        pointed("name", result);
        if (slot != 0 && slot != 0xddddddddddddddddull) {
            text = (WCHAR *)slot;
            put("  text");
            wide(text);
            CoTaskMemFree(text);
        }
    }
    found = 0xddddddddu;
    result = ((ATTR)VT(made)[6])(made, 0xffffffffu, &found);
    line("attributes", result);
    line("  found", found);
    order = (int)0xddddddddu;
    result = ((COMPARE)VT(made)[7])(made, made, 0x10000000u, &order);
    line("compare.self", result);
    line("  order", (DWORD)order);
    pointed("query.item", ((QI)VT(made)[0])(made, IID_ITEM, fresh()));
    line("  release", ((COUNT)VT(made)[2])(made));
    pointed("query.unknown", ((QI)VT(made)[0])(made, IID_UNKNOWN, fresh()));
    unknown = (void *)slot;
    line("  addref", ((COUNT)VT(unknown)[1])(unknown));
    line("  release", ((COUNT)VT(unknown)[2])(unknown));
    line("  release", ((COUNT)VT(unknown)[2])(unknown));
    pointed("query.data", ((QI)VT(made)[0])(made, IID_DATA, fresh()));
    pointed("bind", ((BIND)VT(made)[3])(made, NULL, handler, wanted, fresh()));
    result = ((PARENT)VT(made)[4])(made, fresh());
    pointed("parent", result);
    if (result == 0) {
        parent = (void *)slot;
        line("  release", ((COUNT)VT(parent)[2])(parent));
    }
}

void entry(void) {
    static const WCHAR DIR[] = L"C:\\x64shellitem";
    static const WCHAR FILE_NAME[] = L"C:\\x64shellitem\\file.txt";
    static WCHAR path[260];
    void *made, *list;
    DWORD result, attributes;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64shellitem: start\r\n");
    CreateDirectoryW(DIR, NULL);

    SetLastError(1234);
    list = ILCreateFromPathW(DIR);
    line("il.error", GetLastError());
    line("il.made", list != NULL);
    line("  path", SHGetPathFromIDListW(list, path));
    put("  text");
    wide(path);
    ILFree(list);
    line("il.missing", ILCreateFromPathW(L"C:\\x64shellitem\\none") == NULL);

    attributes = 0xddddddddu;
    result = SHParseDisplayName(DIR, NULL, fresh(), 0x20000000u, &attributes);
    pointed("parse", result);
    line("  attributes", attributes);
    ILFree((void *)slot);
    attributes = 0xddddddddu;
    result = SHParseDisplayName(L"C:\\x64shellitem\\none", NULL, fresh(), 0, &attributes);
    pointed("parse.missing", result);
    line("  attributes", attributes);

    pointed("create.early", SHCreateItemFromParsingName(DIR, NULL, IID_ITEM, fresh()));
    CoInitialize(NULL);
    pointed("create.missing", SHCreateItemFromParsingName(L"C:\\x64shellitem\\none", NULL, IID_ITEM, fresh()));
    pointed("create.data", SHCreateItemFromParsingName(DIR, NULL, IID_DATA, fresh()));
    result = SHCreateItemFromParsingName(DIR, NULL, IID_ITEM, fresh());
    pointed("create", result);
    made = (void *)slot;
    item("folder", made, BHID_STREAM, IID_STREAM);
    line("release", ((COUNT)VT(made)[2])(made));
    CloseHandle(CreateFileW(FILE_NAME, 0x40000000, 0, NULL, 2, 0x80, NULL));
    result = SHCreateItemFromParsingName(FILE_NAME, NULL, IID_ITEM, fresh());
    pointed("create.file", result);
    made = (void *)slot;
    item("file", made, BHID_OBJECT, IID_FOLDER);
    line("release", ((COUNT)VT(made)[2])(made));
    DeleteFileW(FILE_NAME);
    RemoveDirectoryW(DIR);
    put("x64shellitem: end\r\n");
    ExitProcess(42);
}
