/*
 * 消したキーの取っ手を、レジストリの関数に渡したときの答えと、受け取り先に書くもの。
 * 書けない権利の取っ手と、同じ名前で作り直した後の古い取っ手も読む。
 */
#include "out.h"

typedef const unsigned short *WSTR;
typedef unsigned short *WOUT;
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegCreateKeyA(HANDLE key, LPCSTR name, HANDLE *result);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegOpenKeyExW(HANDLE key, WSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegOpenKeyA(HANDLE key, LPCSTR name, HANDLE *result);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegQueryValueExW(HANDLE key, WSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegDeleteValueA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegEnumValueA(HANDLE key, DWORD index, char *name, DWORD *length, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegEnumValueW(HANDLE key, DWORD index, WOUT name, DWORD *length, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegEnumKeyA(HANDLE key, DWORD index, char *name, DWORD size);
IMPORT LONG WINAPI RegEnumKeyExA(HANDLE key, DWORD index, char *name, DWORD *length, DWORD *reserved, char *class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegEnumKeyExW(HANDLE key, DWORD index, WOUT name, DWORD *length, DWORD *reserved, WOUT class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegQueryInfoKeyA(HANDLE key, char *class_name, DWORD *class_length, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_name, DWORD *max_data, DWORD *security, void *written);
IMPORT LONG WINAPI RegQueryValueA(HANDLE key, LPCSTR name, char *data, LONG *size);
IMPORT LONG WINAPI RegSetValueA(HANDLE key, LPCSTR name, DWORD type, LPCSTR data, DWORD size);
IMPORT LONG WINAPI RegGetValueA(HANDLE key, LPCSTR under, LPCSTR name, DWORD flags, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteTreeA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegFlushKey(HANDLE key);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCU ((HANDLE)0x80000001u)
#define KEY_ALL 0xF003Fu
#define KEY_READ 0x20019u
#define KEY_WRITE 0x20006u
#define ROOT "Software\\sake-regdead"
#define UNSET 0xeeeeeeeeu

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void said(const char *label, LONG result) {
    put(label);
    number("answer", (DWORD)result);
    put("\r\n");
}

static void values(const char *label, HANDLE key) {
    char data[8], name[8];
    unsigned short wide_name[8];
    static const unsigned short value[] = {'v', 0};
    DWORD type, size, length;
    LONG result;

    type = size = UNSET;
    size = 8;
    data[0] = 0x5a;
    result = RegQueryValueExA(key, "v", 0, &type, data, &size);
    put(label);
    put(".query");
    number("answer", (DWORD)result);
    number("type", type);
    number("size", size);
    number("data", (unsigned char)data[0]);
    put("\r\n");

    type = UNSET;
    size = 8;
    result = RegQueryValueExW(key, value, 0, &type, 0, &size);
    put(label);
    put(".query.w");
    number("answer", (DWORD)result);
    number("type", type);
    number("size", size);
    put("\r\n");

    type = UNSET;
    size = length = 8;
    name[0] = 0x5a;
    result = RegEnumValueA(key, 0, name, &length, 0, &type, data, &size);
    put(label);
    put(".enum.value");
    number("answer", (DWORD)result);
    number("type", type);
    number("size", size);
    number("length", length);
    number("name", (unsigned char)name[0]);
    put("\r\n");

    type = UNSET;
    size = length = 8;
    wide_name[0] = 0x5a;
    result = RegEnumValueW(key, 0, wide_name, &length, 0, &type, data, &size);
    put(label);
    put(".enum.value.w");
    number("answer", (DWORD)result);
    number("type", type);
    number("size", size);
    number("length", length);
    number("name", wide_name[0]);
    put("\r\n");
}

static void subkeys(const char *label, HANDLE key) {
    char name[8], class_name[8];
    unsigned short wide_name[8], wide_class[8];
    DWORD length, class_length, count, longest, values, written[2];
    LONG result, data_size = 8;
    char data[8];

    name[0] = 0x5a;
    result = RegEnumKeyA(key, 0, name, 8);
    put(label);
    put(".enum.key");
    number("answer", (DWORD)result);
    number("name", (unsigned char)name[0]);
    put("\r\n");

    length = class_length = 8;
    name[0] = class_name[0] = 0x5a;
    written[0] = UNSET;
    result = RegEnumKeyExA(key, 0, name, &length, 0, class_name, &class_length, written);
    put(label);
    put(".enum.key.ex");
    number("answer", (DWORD)result);
    number("length", length);
    number("class", class_length);
    number("name", (unsigned char)name[0]);
    number("written", written[0] != UNSET);
    put("\r\n");

    length = class_length = 8;
    wide_name[0] = wide_class[0] = 0x5a;
    result = RegEnumKeyExW(key, 0, wide_name, &length, 0, wide_class, &class_length, 0);
    put(label);
    put(".enum.key.ex.w");
    number("answer", (DWORD)result);
    number("length", length);
    number("class", class_length);
    number("name", wide_name[0]);
    put("\r\n");

    class_length = 8;
    class_name[0] = 0x5a;
    count = longest = values = written[0] = written[1] = UNSET;
    result = RegQueryInfoKeyA(key, class_name, &class_length, 0, &count, &longest, 0, &values, 0, 0, 0, written);
    put(label);
    put(".info");
    number("answer", (DWORD)result);
    number("class", class_length);
    number("first", (unsigned char)class_name[0]);
    number("keys", count);
    number("longest", longest);
    number("values", values);
    number("low", written[0]);
    number("high", written[1]);
    put("\r\n");

    data[0] = 0x5a;
    result = RegQueryValueA(key, "", data, &data_size);
    put(label);
    put(".default");
    number("answer", (DWORD)result);
    number("size", (DWORD)data_size);
    number("data", (unsigned char)data[0]);
    put("\r\n");

    data_size = 8;
    result = RegQueryValueA(key, "under", data, &data_size);
    put(label);
    put(".default.under");
    number("answer", (DWORD)result);
    number("size", (DWORD)data_size);
    put("\r\n");

    length = 8;
    count = UNSET;
    result = RegGetValueA(key, 0, "v", 0xffff, &count, data, &length);
    put(label);
    put(".get");
    number("answer", (DWORD)result);
    number("type", count);
    number("size", length);
    put("\r\n");
}

static void opened(const char *label, HANDLE given, LONG result, HANDLE key) {
    put(label);
    number("answer", (DWORD)result);
    number("handle", key == (HANDLE)0x5a5a5a5au ? 2 : key == 0 ? 0 : key == given ? 3 : 1);
    put("\r\n");
    if (result == 0 && key != given) RegCloseKey(key);
}

static void opens(HANDLE key) {
    static const unsigned short empty[1] = {0};
    static const LPCSTR names[] = {"", "under", 0};
    for (int at = 0; at < 3; at++) {
        HANDLE found = (HANDLE)0x5a5a5a5au;
        DWORD disposition = UNSET;
        put("name");
        number("at", (DWORD)at);
        put("\r\n");
        LONG result = RegOpenKeyExA(key, names[at], 0, KEY_READ, &found);
        opened(" open.ex", key, result, found);
        found = (HANDLE)0x5a5a5a5au;
        result = RegOpenKeyA(key, names[at], &found);
        opened(" open", key, result, found);
        found = (HANDLE)0x5a5a5a5au;
        result = RegCreateKeyExA(key, names[at], 0, 0, 0, KEY_ALL, 0, &found, &disposition);
        opened(" create.ex", key, result, found);
        put(" create.ex");
        number("disposition", disposition);
        put("\r\n");
        found = (HANDLE)0x5a5a5a5au;
        result = RegCreateKeyA(key, names[at], &found);
        opened(" create", key, result, found);
    }
    HANDLE found = (HANDLE)0x5a5a5a5au;
    LONG result = RegOpenKeyExW(key, empty, 0, KEY_READ, &found);
    opened("open.ex.w.empty", key, result, found);
}

static void writes(const char *label, HANDLE key) {
    static const unsigned char byte = 1;
    put(label);
    put("\r\n");
    said(" set", RegSetValueExA(key, "v", 0, 3, &byte, 1));
    said(" set.default", RegSetValueA(key, "", 1, "x", 1));
    said(" set.default.under", RegSetValueA(key, "under", 1, "x", 1));
    said(" delete.value", RegDeleteValueA(key, "v"));
    said(" delete.value.none", RegDeleteValueA(key, "none"));
    said(" delete.key.under", RegDeleteKeyA(key, "under"));
    said(" delete.key.self", RegDeleteKeyA(key, ""));
    said(" delete.tree", RegDeleteTreeA(key, 0));
    said(" delete.tree.under", RegDeleteTreeA(key, "under"));
    said(" flush", RegFlushKey(key));
}

static HANDLE dead(DWORD access) {
    HANDLE made = 0, held = 0;
    static const unsigned char byte = 1;
    RegCreateKeyExA(HKCU, ROOT "\\dead", 0, "Cl", 0, KEY_ALL, 0, &made, 0);
    RegSetValueExA(made, "v", 0, 3, &byte, 1);
    RegSetValueA(made, "", 1, "d", 1);
    RegOpenKeyExA(HKCU, ROOT "\\dead", 0, access, &held);
    RegCloseKey(made);
    RegDeleteKeyA(HKCU, ROOT "\\dead");
    return held;
}

void entry(void) {
    HANDLE root = 0, all, reader, writer, none, again = 0;
    out = GetStdHandle((DWORD)-11);
    RegCreateKeyA(HKCU, ROOT, &root);

    all = dead(KEY_ALL);
    values("all", all);
    subkeys("all", all);
    opens(all);
    writes("all", all);

    reader = dead(KEY_READ);
    values("reader", reader);
    writes("reader", reader);

    writer = dead(KEY_WRITE);
    values("writer", writer);
    subkeys("writer", writer);

    none = dead(0x20000u);
    values("control", none);
    writes("control", none);

    {
        HANDLE live = 0;
        RegOpenKeyExA(HKCU, ROOT, 0, KEY_WRITE, &live);
        values("live.writer", live);
        subkeys("live.writer", live);
        RegCloseKey(live);
    }

    RegCreateKeyA(HKCU, ROOT "\\dead", &again);
    values("recreated", all);
    said("recreated.set", RegSetValueExA(all, "v", 0, 3, "a", 1));
    values("new", again);
    RegCloseKey(again);
    RegDeleteKeyA(HKCU, ROOT "\\dead");

    said("close", RegCloseKey(all));
    said("close.again", RegCloseKey(all));
    RegCloseKey(reader);
    RegCloseKey(writer);
    RegCloseKey(none);
    RegCloseKey(root);
    RegDeleteKeyA(HKCU, ROOT);
    put("regdead: end\r\n");
    ExitProcess(42);
}
