/*
 * レジストリの縦断シナリオ (advapi32 の RegOpenKeyExA・RegCreateKeyExA・RegSetValueExA・
 * RegQueryValueExA・RegFlushKey・RegEnumKeyExA・RegDeleteValueA・RegDeleteKeyA・RegCloseKey):
 *
 * - 無いキー (Borland の Locales) を開く。
 * - キーを作る (作った・既にあった)、値を書いて読む (REG_SZ・REG_DWORD・REG_BINARY、0 で終わらない
 *   REG_SZ、大きさだけを問う、受け取り先が小さい、無い値、既定の値)、値とキーを消す。
 * - 作った子のキーの並び (大文字と小文字・記号の混ざった名前)。Windows の持つキーの並びは実機でも
 *   動かすたびに変わる (入れたソフトが増える) ので書かない。
 * - 閉じたキーをまた閉じる。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値 (エラーの番号) と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef HANDLE HKEY;
typedef long LONG_RESULT;

IMPORT LONG_RESULT WINAPI RegOpenKeyExA(HKEY key, LPCSTR name, DWORD options, DWORD access, HKEY *result);
IMPORT LONG_RESULT WINAPI RegCreateKeyExA(HKEY key, LPCSTR name, DWORD reserved, LPCSTR klass, DWORD options, DWORD access,
                                          LPVOID security, HKEY *result, DWORD *disposition);
IMPORT LONG_RESULT WINAPI RegCloseKey(HKEY key);
IMPORT LONG_RESULT WINAPI RegQueryValueExA(HKEY key, LPCSTR name, DWORD *reserved, DWORD *type, BYTE *data, DWORD *size);
IMPORT LONG_RESULT WINAPI RegSetValueExA(HKEY key, LPCSTR name, DWORD reserved, DWORD type, const BYTE *data, DWORD size);
IMPORT LONG_RESULT WINAPI RegFlushKey(HKEY key);
IMPORT LONG_RESULT WINAPI RegEnumKeyExA(HKEY key, DWORD index, char *name, DWORD *name_len, DWORD *reserved, char *klass,
                                        DWORD *class_len, LPVOID time);
IMPORT LONG_RESULT WINAPI RegDeleteKeyA(HKEY key, LPCSTR name);
IMPORT LONG_RESULT WINAPI RegDeleteValueA(HKEY key, LPCSTR name);

#define MARK 1234u
#define HKEY_CURRENT_USER ((HKEY)0x80000001u)
#define HKEY_LOCAL_MACHINE ((HKEY)0x80000002u)
#define KEY_READ 0x20019u
#define KEY_ALL_ACCESS 0xF003Fu
#define REG_SZ 1u
#define REG_BINARY 3u
#define REG_DWORD 4u

/* 値 (エラーの番号) と最後のエラーを書く。 */
static void result(const char *name, LONG_RESULT value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* `root` の `path` の下のキーの名前を書く。 */
static void list(const char *name, HKEY root, const char *path) {
    HKEY key;
    DWORD i;
    LONG_RESULT got;
    SetLastError(MARK);
    got = RegOpenKeyExA(root, path, 0, KEY_READ, &key);
    result(name, got);
    if (got != 0) {
        return;
    }
    for (i = 0;; i++) {
        char text[256];
        DWORD len = sizeof text;
        got = RegEnumKeyExA(key, i, text, &len, NULL, NULL, NULL, NULL);
        if (got != 0) {
            put(name);
            put(".end=");
            put_hex((DWORD)got);
            put("\r\n");
            break;
        }
        put(name);
        put(".key=");
        put(text);
        put("\r\n");
    }
    RegCloseKey(key);
}

/* 値を読み、エラーの番号・種類・大きさ・中身を書く。 */
static void query(const char *name, HKEY key, LPCSTR value, DWORD capacity) {
    BYTE data[64];
    DWORD type = 0xEEEEEEEEu;
    DWORD size = capacity;
    DWORD i;
    LONG_RESULT got;
    for (i = 0; i < sizeof data; i++) {
        data[i] = 0xCC;
    }
    SetLastError(MARK);
    got = RegQueryValueExA(key, value, NULL, &type, capacity == 0xFFFFu ? NULL : data, &size);
    result(name, got);
    put(name);
    put(".type=");
    put_hex(type);
    put(" size=");
    put_hex(size);
    put(" data=");
    for (i = 0; i < 12; i++) {
        put_hex(data[i]);
        put(" ");
    }
    put("\r\n");
}

static void absent(void) {
    HKEY key = NULL;
    SetLastError(MARK);
    result("absent.user", RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\Borland\\Locales", 0, KEY_ALL_ACCESS, &key));
    line("absent.user.key", (DWORD)key);
    SetLastError(MARK);
    result("absent.machine", RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\Borland\\Locales", 0, KEY_ALL_ACCESS, &key));
    SetLastError(MARK);
    result("absent.vendor", RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\Borland", 0, KEY_READ, &key));
}

/* 並びを測る子のキーの名前。 */
static const char *const CHILDREN[] = {"b", "A", "c", "_x", "Z1", "a1", "[", "~"};
#define CHILD_COUNT (sizeof CHILDREN / sizeof CHILDREN[0])

/* 前の実行が残したかもしれないキーを消す。 */
static void cleanup(void) {
    HKEY parent;
    DWORD i;
    RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\sake-registry-test\\inner");
    if (RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\sake-registry-test", 0, KEY_ALL_ACCESS, &parent) == 0) {
        for (i = 0; i < CHILD_COUNT; i++) {
            RegDeleteKeyA(parent, CHILDREN[i]);
        }
        RegCloseKey(parent);
    }
    RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\sake-registry-test");
}

/* 子のキーを作り、並びを書いてから消す。 */
static void order(void) {
    HKEY parent;
    DWORD i;
    RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\sake-registry-test", 0, KEY_ALL_ACCESS, &parent);
    for (i = 0; i < CHILD_COUNT; i++) {
        HKEY child;
        if (RegCreateKeyExA(parent, CHILDREN[i], 0, NULL, 0, KEY_ALL_ACCESS, NULL, &child, NULL) == 0) {
            RegCloseKey(child);
        }
    }
    list("order", HKEY_CURRENT_USER, "Software\\sake-registry-test");
    for (i = 0; i < CHILD_COUNT; i++) {
        RegDeleteKeyA(parent, CHILDREN[i]);
    }
    RegCloseKey(parent);
}

static void values(void) {
    HKEY key = NULL;
    HKEY again = NULL;
    DWORD disposition = 0xEEEEEEEEu;
    DWORD number = 0x12345678u;
    static const BYTE bytes[3] = {1, 2, 3};
    cleanup();
    SetLastError(MARK);
    result("create", RegCreateKeyExA(HKEY_CURRENT_USER, "Software\\sake-registry-test\\inner", 0, NULL, 0, KEY_ALL_ACCESS, NULL, &key, &disposition));
    line("create.disposition", disposition);
    SetLastError(MARK);
    result("create.again", RegCreateKeyExA(HKEY_CURRENT_USER, "Software\\sake-registry-test\\inner", 0, NULL, 0, KEY_ALL_ACCESS, NULL, &again, &disposition));
    line("create.again.disposition", disposition);
    line("create.again.distinct", (DWORD)(again != key));
    SetLastError(MARK);
    result("close.again", RegCloseKey(again));
    SetLastError(MARK);
    result("set.sz", RegSetValueExA(key, "name", 0, REG_SZ, (const BYTE *)"value", 6));
    SetLastError(MARK);
    result("set.sz_open", RegSetValueExA(key, "open", 0, REG_SZ, (const BYTE *)"abc", 3));
    SetLastError(MARK);
    result("set.dword", RegSetValueExA(key, "number", 0, REG_DWORD, (const BYTE *)&number, 4));
    SetLastError(MARK);
    result("set.binary", RegSetValueExA(key, "bytes", 0, REG_BINARY, bytes, 3));
    SetLastError(MARK);
    result("flush", RegFlushKey(key));
    query("query.sz", key, "name", 64);
    query("query.sz_open", key, "open", 64);
    query("query.dword", key, "number", 64);
    query("query.binary", key, "bytes", 64);
    query("query.size_only", key, "name", 0xFFFFu);
    query("query.size_only_open", key, "open", 0xFFFFu);
    query("query.small", key, "name", 3);
    query("query.exact", key, "name", 6);
    query("query.between", key, "name", 8);
    query("query.wide", key, "name", 12);
    query("query.open_exact", key, "open", 4);
    query("query.open_wide", key, "open", 6);
    query("query.dword_small", key, "number", 3);
    query("query.missing", key, "missing", 64);
    query("query.default", key, NULL, 64);
    query("query.case", key, "NAME", 64);
    SetLastError(MARK);
    result("delete.value", RegDeleteValueA(key, "name"));
    query("query.deleted", key, "name", 64);
    SetLastError(MARK);
    result("delete.value.missing", RegDeleteValueA(key, "name"));
    order();
    {
        HKEY parent;
        char text[8];
        DWORD len = 4;
        RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\sake-registry-test", 0, KEY_READ, &parent);
        SetLastError(MARK);
        result("enum.small", RegEnumKeyExA(parent, 0, text, &len, NULL, NULL, NULL, NULL));
        line("enum.small.len", len);
        len = 6;
        SetLastError(MARK);
        result("enum.exact", RegEnumKeyExA(parent, 0, text, &len, NULL, NULL, NULL, NULL));
        line("enum.exact.len", len);
        RegCloseKey(parent);
    }
    SetLastError(MARK);
    result("open.created", RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\SAKE-REGISTRY-TEST\\Inner", 0, KEY_READ, &again));
    query("open.created.value", again, "number", 64);
    RegCloseKey(again);
    SetLastError(MARK);
    result("close", RegCloseKey(key));
    SetLastError(MARK);
    result("close.closed", RegCloseKey(key));
    SetLastError(MARK);
    result("delete.parent", RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\sake-registry-test"));
    SetLastError(MARK);
    result("delete.inner", RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\sake-registry-test\\inner"));
    SetLastError(MARK);
    result("delete.outer", RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\sake-registry-test"));
    SetLastError(MARK);
    result("delete.gone", RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\sake-registry-test"));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("registry: start\r\n");
    absent();
    values();
    put("registry: exit\r\n");
    ExitProcess(42);
}
