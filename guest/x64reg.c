/*
 * x64 のアプリが呼ぶ advapi32 のレジストリの関数のうち、キーを作る・開く・並べる・調べる・消すもの。開いたキーのハンドルは 8 バイトで書き戻る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、機械や実行で変わる値 (ハンドル、時刻) を含めない。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned long long ULONG_PTR;
typedef void *HKEY;

IMPORT LONG WINAPI RegCreateKeyA(HKEY key, const char *name, HKEY *result);
IMPORT LONG WINAPI RegCreateKeyW(HKEY key, const WCHAR *name, HKEY *result);
IMPORT LONG WINAPI RegOpenKeyA(HKEY key, const char *name, HKEY *result);
IMPORT LONG WINAPI RegOpenKeyW(HKEY key, const WCHAR *name, HKEY *result);
IMPORT LONG WINAPI RegCloseKey(HKEY key);
IMPORT LONG WINAPI RegFlushKey(HKEY key);
IMPORT LONG WINAPI RegSetValueA(HKEY key, const char *name, DWORD type, const char *data, DWORD size);
IMPORT LONG WINAPI RegQueryValueA(HKEY key, const char *name, char *data, LONG *size);
IMPORT LONG WINAPI RegQueryInfoKeyA(HKEY key, char *class_name, DWORD *class_length, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_name, DWORD *max_data, DWORD *security, void *written);
IMPORT LONG WINAPI RegEnumKeyA(HKEY key, DWORD index, char *name, DWORD room);
IMPORT LONG WINAPI RegEnumKeyW(HKEY key, DWORD index, WCHAR *name, DWORD room);
IMPORT LONG WINAPI RegEnumKeyExA(HKEY key, DWORD index, char *name, DWORD *length, DWORD *reserved, char *class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegEnumValueA(HKEY key, DWORD index, char *name, DWORD *length, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegEnumValueW(HKEY key, DWORD index, WCHAR *name, DWORD *length, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegDeleteValueA(HKEY key, const char *name);
IMPORT LONG WINAPI RegDeleteKeyA(HKEY key, const char *name);
IMPORT LONG WINAPI RegDeleteKeyExA(HKEY key, const char *name, DWORD access, DWORD reserved);
IMPORT LONG WINAPI RegDeleteKeyExW(HKEY key, const WCHAR *name, DWORD access, DWORD reserved);
IMPORT LONG WINAPI RegDeleteTreeW(HKEY key, const WCHAR *name);

#define USER ((HKEY)(ULONG_PTR)0xffffffff80000001ull)

static const WCHAR WIDE_CHILD[] = {'w', 'i', 'd', 'e', 0};

/* 開いたキーの受け取り先は、上の 4 バイトも書き換わる。 */
static void report(const char *what, LONG status, HKEY key) {
    line(what, (DWORD)status);
    line("  whole", ((ULONG_PTR)key >> 32) != 0x5a5a5a5aull);
    line("  null", key == NULL);
}

/* 受け取り先は呼んだ後で読む (引数の評価の順は決まっていない)。 */
#define OPENED(what, call, key)          \
    do {                                  \
        LONG status = (call);             \
        report(what, status, (key));      \
    } while (0)

static void make(HKEY *root) {
    HKEY junk = (HKEY)(ULONG_PTR)0x5a5a5a5a5a5a5a5aull;
    HKEY key = junk;
    OPENED("create_a", RegCreateKeyA(USER, "Software\\sake-x64-reg", root), *root);
    OPENED("create_w", RegCreateKeyW(*root, WIDE_CHILD, &key), key);
    RegCloseKey(key);
    key = junk;
    line("same", (DWORD)RegCreateKeyA(USER, "", &key));
    line("  is_user", key == USER);
    key = junk;
    OPENED("open_a", RegOpenKeyA(*root, "wide", &key), key);
    RegCloseKey(key);
    key = junk;
    OPENED("open_w", RegOpenKeyW(*root, WIDE_CHILD, &key), key);
    RegCloseKey(key);
    key = junk;
    OPENED("open_missing", RegOpenKeyA(*root, "missing", &key), key);
    key = junk;
    OPENED("open_bad_handle", RegOpenKeyA((HKEY)(ULONG_PTR)0x1234, "wide", &key), key);
    line("flush", (DWORD)RegFlushKey(*root));
}

static void values(HKEY root) {
    char name[64], data[64];
    WCHAR wide[64];
    DWORD length = 64, size = 64, type = 0, keys = 0, longest = 0, count = 0, longest_name = 0, longest_data = 0;
    LONG room = 64;
    line("set", (DWORD)RegSetValueA(root, "sub", 1, "text", 4));
    line("query", (DWORD)RegQueryValueA(root, "sub", data, &room));
    line("  size", (DWORD)room);
    line("  first", (unsigned char)data[0]);
    line("set_own", (DWORD)RegSetValueA(root, NULL, 1, "own", 3));
    line("enum_value_a", (DWORD)RegEnumValueA(root, 0, name, &length, NULL, &type, data, &size));
    line("  length", length);
    line("  type", type);
    line("  size", size);
    length = 64;
    size = 64;
    line("enum_value_w", (DWORD)RegEnumValueW(root, 0, wide, &length, NULL, &type, data, &size));
    line("  length", length);
    line("  size", size);
    line("info", (DWORD)RegQueryInfoKeyA(root, NULL, NULL, NULL, &keys, &longest, NULL, &count, &longest_name, &longest_data, NULL, NULL));
    line("  keys", keys);
    line("  longest_key", longest);
    line("  values", count);
    line("  longest_data", longest_data);
    line("delete_value", (DWORD)RegDeleteValueA(root, NULL));
    line("delete_value_again", (DWORD)RegDeleteValueA(root, NULL));
}

static void list(HKEY root) {
    char name[64];
    WCHAR wide[64];
    DWORD length = 64;
    line("enum_a", (DWORD)RegEnumKeyA(root, 0, name, 64));
    line("  first", (unsigned char)name[0]);
    line("enum_w", (DWORD)RegEnumKeyW(root, 1, wide, 64));
    line("  first", wide[0]);
    line("enum_ex_a", (DWORD)RegEnumKeyExA(root, 0, name, &length, NULL, NULL, NULL, NULL));
    line("  length", length);
    line("enum_end", (DWORD)RegEnumKeyA(root, 2, name, 64));
}

static void drop(HKEY root) {
    static const WCHAR path[] = {'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', '\\', 's', 'a', 'k', 'e', '-', 'x', '6', '4', '-', 'r', 'e', 'g', 0};
    line("delete_a", (DWORD)RegDeleteKeyA(root, "sub"));
    line("delete_ex_a", (DWORD)RegDeleteKeyExA(root, "sub", 0, 0));
    line("delete_ex_w", (DWORD)RegDeleteKeyExW(root, WIDE_CHILD, 0, 0));
    line("delete_tree", (DWORD)RegDeleteTreeW(root, NULL));
    line("close", (DWORD)RegCloseKey(root));
    line("delete_root", (DWORD)RegDeleteKeyExW(USER, path, 0, 0));
}

void entry(void) {
    HKEY root = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    make(&root);
    values(root);
    list(root);
    drop(root);
    ExitProcess(42);
}
