/*
 * UTF-16 の名前のレジストリの縦断シナリオ (advapi32 の RegOpenKeyExW・RegCreateKeyW・RegCreateKeyExW・RegQueryValueExW・
 * RegSetValueExW・RegDeleteKeyW)。Unity 5.6 は HKEY_CURRENT_USER の下の `Software\<会社>\<日本語の題名>` を KEY_READ で開き、無ければ
 * RegCreateKeyW で作って PlayerPrefs を書く。
 *
 * 答え (0 が成功) と最後のエラー (前に 1234 にする) を書く。値は A の版でも読み、同じ所にあることを確かめる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef const unsigned short *WSTR;
IMPORT LONG WINAPI RegOpenKeyExW(HANDLE key, WSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegCreateKeyW(HANDLE key, WSTR name, HANDLE *result);
IMPORT LONG WINAPI RegCreateKeyExW(HANDLE key, WSTR name, DWORD reserved, WSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegQueryValueExW(HANDLE key, WSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegSetValueExW(HANDLE key, WSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteKeyW(HANDLE key, WSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define MARK 1234u
#define HKCU ((HANDLE)0x80000001u)
#define KEEP ((HANDLE)0x5A5A5A5Au)
#define KEY_READ 0x20019u
#define KEY_ALL 0xF003Fu

static const unsigned short ROOT[] = {'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', '\\', 's', 'a', 'k', 'e', '-', 'r', 'e', 'g', 'w', 0};
static const unsigned short DEEP[] = {'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', '\\', 's', 'a', 'k', 'e', '-', 'r', 'e', 'g', 'w', '\\', 'd', 'u', 'a', 'l', '\\', 0x4F53, 0x9A13, 0x7248, 0};
static const unsigned short DEEP_UPPER[] = {'S', 'O', 'F', 'T', 'W', 'A', 'R', 'E', '\\', 'S', 'A', 'K', 'E', '-', 'R', 'E', 'G', 'W', '\\', 'D', 'U', 'A', 'L', '\\', 0x4F53, 0x9A13, 0x7248, 0};
static const unsigned short DUAL[] = {'d', 'u', 'a', 'l', 0};
static const unsigned short JAPANESE[] = {0x4F53, 0x9A13, 0x7248, 0};
static const unsigned short NUMBER[] = {'n', 'u', 'm', 'b', 'e', 'r', 0};
static const unsigned short TEXT[] = {'t', 'e', 'x', 't', 0};
static const unsigned short WIDE_VALUE[] = {0x30BD, 0x8868, 0};
static const unsigned short MISSING[] = {'n', 'o', 'n', 'e', 0};
static const unsigned short EMPTY[] = {0};

static void row(const char *name, LONG result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
}

static HANDLE open(const char *name, HANDLE parent, WSTR path, DWORD access) {
    HANDLE key = KEEP;
    LONG result;
    SetLastError(MARK);
    result = RegOpenKeyExW(parent, path, 0, access, &key);
    row(name, result);
    put(key == KEEP ? " kept\r\n" : key == NULL ? " zero\r\n" : key == parent ? " parent\r\n" : " key\r\n");
    return key;
}

static HANDLE create(const char *name, HANDLE parent, WSTR path) {
    HANDLE key = KEEP;
    LONG result;
    SetLastError(MARK);
    result = RegCreateKeyW(parent, path, &key);
    row(name, result);
    put(key == KEEP ? " kept\r\n" : key == NULL ? " zero\r\n" : key == parent ? " parent\r\n" : " key\r\n");
    return key;
}

static void query(const char *name, HANDLE key, WSTR value, DWORD room, DWORD with_data) {
    unsigned char data[64];
    DWORD type = 0xA5A5A5A5u, size = room, i;
    LONG result;
    for (i = 0; i < sizeof data; i++) {
        data[i] = 0xCC;
    }
    SetLastError(MARK);
    result = RegQueryValueExW(key, value, NULL, &type, with_data ? data : NULL, &size);
    row(name, result);
    put(" type=");
    put_hex(type);
    put(" size=");
    put_hex(size);
    put(" data=");
    for (i = 0; i < 12; i += 4) {
        put_hex(*(DWORD *)&data[i]);
        put(i == 8 ? "\r\n" : ",");
    }
}

static void set(const char *name, HANDLE key, WSTR value, DWORD type, const void *data, DWORD size) {
    LONG result;
    SetLastError(MARK);
    result = RegSetValueExW(key, value, 0, type, data, size);
    row(name, result);
    put("\r\n");
}

static void clear(void) {
    HANDLE key;
    if (RegOpenKeyExW(HKCU, ROOT, 0, KEY_ALL, &key) == 0) {
        HANDLE dual;
        if (RegOpenKeyExW(key, DUAL, 0, KEY_ALL, &dual) == 0) {
            RegDeleteKeyW(dual, JAPANESE);
            RegCloseKey(dual);
        }
        RegDeleteKeyA(key, "dual");
        RegCloseKey(key);
    }
    RegDeleteKeyA(HKCU, "Software\\sake-regw");
}

void entry(void) {
    HANDLE key, again, child;
    DWORD number = 0x12345678u, type = 0, size, disposition = 99;
    unsigned char bytes[64];
    LONG result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regw: start\r\n");
    clear();
    open("open.missing", HKCU, DEEP, KEY_READ);
    key = create("create.deep", HKCU, DEEP);
    again = create("create.again", HKCU, DEEP);
    RegCloseKey(again);
    again = open("open.read", HKCU, DEEP, KEY_READ);
    query("query.missing", again, MISSING, 4, 1);
    query("query.default.missing", again, NULL, 4, 1);
    set("set.number", key, NUMBER, 4, &number, 4);
    set("set.text", key, TEXT, 1, JAPANESE, 8);
    set("set.binary", key, WIDE_VALUE, 3, "sake\0pp", 7);
    set("set.unterminated", key, MISSING, 1, JAPANESE, 6);
    set("set.default", key, NULL, 1, TEXT, 10);
    set("set.readonly", again, NUMBER, 4, &number, 4);
    query("query.number", again, NUMBER, 4, 1);
    query("query.number.small", again, NUMBER, 2, 1);
    query("query.number.size", again, NUMBER, 0, 0);
    query("query.text", again, TEXT, 64, 1);
    query("query.text.small", again, TEXT, 6, 1);
    query("query.binary", again, WIDE_VALUE, 64, 1);
    query("query.unterminated", again, MISSING, 64, 1);
    query("query.unterminated.exact", again, MISSING, 6, 1);
    query("query.default", again, NULL, 64, 1);
    query("query.default.empty", again, EMPTY, 64, 1);
    size = sizeof bytes;
    SetLastError(MARK);
    result = RegQueryValueExA(again, "number", NULL, &type, bytes, &size);
    row("ansi.number", result);
    put(" size=");
    put_hex(size);
    put("\r\n");
    size = sizeof bytes;
    SetLastError(MARK);
    result = RegQueryValueExA(again, "", NULL, &type, bytes, &size);
    row("ansi.default", result);
    put(" size=");
    put_hex(size);
    put(" first=");
    put_hex(*(DWORD *)bytes);
    put("\r\n");
    RegCloseKey(again);
    again = open("open.upper", HKCU, DEEP_UPPER, KEY_READ);
    query("query.upper", again, NUMBER, 4, 1);
    RegCloseKey(again);
    child = open("open.empty", key, EMPTY, KEY_READ);
    RegCloseKey(child);
    child = open("open.null", key, NULL, KEY_READ);
    RegCloseKey(child);
    open("open.closed", KEEP, DUAL, KEY_READ);
    open("open.root.null", HKCU, NULL, KEY_READ);
    create("create.empty", HKCU, EMPTY);
    child = KEEP;
    SetLastError(MARK);
    result = RegCreateKeyExW(HKCU, DEEP, 0, NULL, 0, KEY_ALL, NULL, &child, &disposition);
    row("createex.again", result);
    put(" disposition=");
    put_hex(disposition);
    put("\r\n");
    RegCloseKey(child);
    RegCloseKey(key);
    clear();
    open("open.gone", HKCU, DEEP, KEY_READ);
    put("regw: exit\r\n");
    ExitProcess(42);
}
