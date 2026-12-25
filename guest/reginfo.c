/*
 * レジストリのキーの情報と既定の値の縦断シナリオ (advapi32 の RegQueryInfoKeyA・RegQueryInfoKeyW・RegQueryValueA・
 * RegSetValueA)。
 *
 * HKEY_CURRENT_USER\Software\SakeRegInfo の下だけを使い、終わりに消す。答え (0 が成功) と、入れ物の触れた所までの
 * バイトを書く (触れていない所は 0xCD のまま)。最後に書いた時刻は、前後の時刻との大小だけを書く。
 */
#include "sehseen.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD low;
    DWORD high;
} TIME;

IMPORT LONG WINAPI RegCreateKeyA(HANDLE key, LPCSTR name, HANDLE *made);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *made);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegDeleteTreeA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegQueryInfoKeyA(HANDLE key, void *kind, DWORD *kind_size, DWORD *reserved, DWORD *keys, DWORD *longest_key, DWORD *longest_kind, DWORD *values, DWORD *longest_value, DWORD *longest_data, DWORD *security, TIME *time);
IMPORT LONG WINAPI RegQueryInfoKeyW(HANDLE key, void *kind, DWORD *kind_size, DWORD *reserved, DWORD *keys, DWORD *longest_key, DWORD *longest_kind, DWORD *values, DWORD *longest_value, DWORD *longest_data, DWORD *security, TIME *time);
IMPORT LONG WINAPI RegQueryValueA(HANDLE key, LPCSTR name, void *data, LONG *size);
IMPORT LONG WINAPI RegSetValueA(HANDLE key, LPCSTR name, DWORD type, LPCSTR data, DWORD size);

#define MARK 1234u
#define UNSET 0xCDCDCDCDu
#define USER ((HANDLE)0x80000001u)
#define HOME "Software\\SakeRegInfo"
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static unsigned char data[0x80];
static HANDLE home;

static void result(const char *name, LONG value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)value);
    if (error != MARK) {
        put(" last=");
        put_hex(error);
    }
    SetLastError(MARK);
}

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < sizeof data; i++) {
        data[i] = 0xCD;
    }
}

/* `from` から `count` バイトのうち、触れた所まで。 */
static void bytes(DWORD from, DWORD count) {
    static const char HEX[] = "0123456789abcdef";
    char text[2 * sizeof data + 1];
    DWORD end = count;
    DWORD i;
    while (end != 0 && data[from + end - 1] == 0xCD) {
        end--;
    }
    for (i = 0; i < end; i++) {
        text[2 * i] = HEX[data[from + i] >> 4];
        text[2 * i + 1] = HEX[data[from + i] & 15];
    }
    text[2 * end] = 0;
    put(" [");
    put(text);
    put("]");
}

static void information(const char *name, HANDLE key) {
    DWORD wide;
    for (wide = 0; wide < 2; wide++) {
        DWORD got[6];
        DWORD size = 8;
        DWORD i;
        TIME time = {UNSET, UNSET};
        for (i = 0; i < 6; i++) {
            got[i] = UNSET;
        }
        clear();
        put("info ");
        put(name);
        result(wide ? " w" : " a", (wide ? RegQueryInfoKeyW : RegQueryInfoKeyA)(key, data, &size, NULL, &got[0], &got[1], &got[2], &got[3], &got[4], &got[5], NULL, &time));
        number("size", size);
        bytes(0, sizeof data);
        for (i = 0; i < 6; i++) {
            put(" ");
            put_hex(got[i]);
        }
        number("timed", time.high != UNSET);
        put("\r\n");
    }
}

static void informations(void) {
    static const DWORD ACCESSES[] = {0x20019, 0x0001, 0x0002, 0x0008};
    static const DWORD NUMBER = 1;
    HANDLE key;
    DWORD size;
    DWORD reserved = 0;
    DWORD i;
    information("empty", home);
    RegCreateKeyA(home, "a\\b", &key);
    RegCloseKey(key);
    RegCreateKeyA(home, "longest key", &key);
    RegCloseKey(key);
    information("keys", home);
    RegSetValueExA(home, "n", 0, 4, &NUMBER, 4);
    information("number", home);
    RegSetValueExA(home, "longest value", 0, 1, "abc", 4);
    RegSetValueExA(home, "x", 0, 1, "abcdefgh", 8);
    information("texts", home);
    RegSetValueExA(home, NULL, 0, 3, "0123456789012345678901234", 25);
    information("bytes", home);
    information("bad", (HANDLE)0x5A5A5A5Au);
    information("null", NULL);
    for (i = 0; i < COUNT(ACCESSES); i++) {
        RegOpenKeyExA(home, NULL, 0, ACCESSES[i], &key);
        SetLastError(MARK);
        put("rights");
        number("access", ACCESSES[i]);
        result(" info", RegQueryInfoKeyA(key, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL));
        put("\r\n");
        RegCloseKey(key);
    }
    put("receivers");
    result(" none", RegQueryInfoKeyA(home, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL));
    result(" reserved", RegQueryInfoKeyA(home, NULL, NULL, &reserved, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL));
    result(" nosize", RegQueryInfoKeyA(home, data, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL));
    size = 0;
    clear();
    result(" noroom", RegQueryInfoKeyA(home, data, &size, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL));
    number("size", size);
    bytes(0, sizeof data);
    size = 8;
    result(" sizeonly", RegQueryInfoKeyW(home, NULL, &size, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL));
    number("size", size);
    put("\r\n");
}

static void query(const char *what, HANDLE key, const char *name, LONG room) {
    LONG size = room;
    put("query ");
    put(what);
    number("room", (DWORD)room);
    clear();
    result(" r", RegQueryValueA(key, name, data, &size));
    bytes(0, sizeof data);
    number("size", (DWORD)size);
    size = room;
    result(" nodata", RegQueryValueA(key, name, NULL, &size));
    number("size", (DWORD)size);
    put("\r\n");
}

static void set(const char *what, const char *name, DWORD type, const char *text, DWORD size) {
    put("set ");
    put(what);
    result(" r", RegSetValueA(home, name, type, text, size));
    put("\r\n");
}

static void show(const char *what, const char *name) {
    HANDLE key;
    DWORD type = UNSET;
    DWORD size = sizeof data;
    put("show ");
    put(what);
    if (RegOpenKeyExA(home, name, 0, 0x20019, &key) != 0) {
        put(" nokey\r\n");
        SetLastError(MARK);
        return;
    }
    clear();
    result(" r", RegQueryValueExA(key, NULL, NULL, &type, data, &size));
    number("type", type);
    number("size", size);
    bytes(0, sizeof data);
    put("\r\n");
    RegCloseKey(key);
}

static void defaults(void) {
    static const LONG ROOMS[] = {0, 1, 5, 6, 0x20};
    static const char *const NAMES[] = {NULL, "", "sub", "no\\such"};
    static const DWORD NUMBER = 7;
    HANDLE key;
    DWORD i;
    RegDeleteTreeA(home, NULL);
    SetLastError(MARK);
    query("unset", home, NULL, 0x20);
    set("top", NULL, 1, "hello", 0);
    show("top", NULL);
    set("sub", "sub", 1, "value", 99);
    show("sub", "sub");
    set("empty name", "", 1, "again", 5);
    show("top", NULL);
    set("deep", "d\\e\\f", 1, "", 0);
    show("deep", "d\\e\\f");
    set("expand", "typed", 2, "x", 1);
    set("dword", "typed", 4, "x", 1);
    set("binary", "typed", 3, "x", 1);
    set("none", "typed", 0, "x", 1);
    show("typed", "typed");
    for (i = 0; i < COUNT(ROOMS); i++) {
        DWORD k;
        for (k = 0; k < COUNT(NAMES); k++) {
            number("name", k);
            put("\r\n");
            query("text", home, NAMES[k], ROOMS[i]);
        }
    }
    RegCreateKeyA(home, "number", &key);
    RegSetValueExA(key, NULL, 0, 4, &NUMBER, 4);
    RegCloseKey(key);
    SetLastError(MARK);
    query("dword", home, "number", 0x20);
    query("bad", (HANDLE)0x5A5A5A5Au, NULL, 0x20);
    put("size null");
    result(" r", RegQueryValueA(home, NULL, data, NULL));
    result(" both", RegQueryValueA(home, NULL, NULL, NULL));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("reginfo: start\r\n");
    RegDeleteTreeA(USER, HOME);
    RegCreateKeyA(USER, HOME, &home);
    SetLastError(MARK);
    informations();
    defaults();
    RegCloseKey(home);
    RegDeleteTreeA(USER, HOME);
    put("reginfo: end\r\n");
    ExitProcess(42);
}
