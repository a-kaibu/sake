/*
 * レジストリの残りの縦断シナリオ (advapi32 の RegCreateKeyA・RegOpenKeyW・RegDeleteKeyExA・RegDeleteKeyExW・RegDeleteTreeA・
 * RegDeleteTreeW・RegDeleteValueW・RegEnumKeyA・RegEnumKeyW・RegEnumKeyExW・RegEnumValueW・RegGetValueA・RegGetValueW・
 * RegQueryInfoKeyA・RegQueryInfoKeyW・RegQueryValueA・RegSetValueA)。
 *
 * HKEY_CURRENT_USER\Software\SakeRegMore の下だけを使い、終わりに消す。
 *
 * - enum: 入れ物の大きさと番号ごとの、キーと値の列挙。
 * - info: キーと値の数と長さの最大。
 * - value: 既定の値 (RegSetValueA・RegQueryValueA)、副キーつき。
 * - get: RegGetValue の型の絞り・終わりの 0・展開・0 で埋める旗。
 * - tree・delete: 子のあるキー・無いキー・開いているキー・消したキーのハンドル。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT LONG WINAPI RegCreateKeyA(HANDLE key, LPCSTR name, HANDLE *made);
IMPORT LONG WINAPI RegOpenKeyW(HANDLE key, const WCHAR *name, HANDLE *made);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteKeyExA(HANDLE key, LPCSTR name, DWORD access, DWORD reserved);
IMPORT LONG WINAPI RegDeleteKeyExW(HANDLE key, const WCHAR *name, DWORD access, DWORD reserved);
IMPORT LONG WINAPI RegDeleteTreeA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteTreeW(HANDLE key, const WCHAR *name);
IMPORT LONG WINAPI RegDeleteValueW(HANDLE key, const WCHAR *name);
IMPORT LONG WINAPI RegEnumKeyA(HANDLE key, DWORD index, char *name, DWORD size);
IMPORT LONG WINAPI RegEnumKeyW(HANDLE key, DWORD index, WCHAR *name, DWORD size);
IMPORT LONG WINAPI RegEnumKeyExW(HANDLE key, DWORD index, WCHAR *name, DWORD *size, DWORD *reserved, WCHAR *kind, DWORD *kind_size, DWORD *time);
IMPORT LONG WINAPI RegEnumValueW(HANDLE key, DWORD index, WCHAR *name, DWORD *size, DWORD *reserved, DWORD *type, void *data, DWORD *data_size);
IMPORT LONG WINAPI RegGetValueA(HANDLE key, LPCSTR name, LPCSTR value, DWORD flags, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegGetValueW(HANDLE key, const WCHAR *name, const WCHAR *value, DWORD flags, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegQueryInfoKeyA(HANDLE key, char *kind, DWORD *kind_size, DWORD *reserved, DWORD *keys, DWORD *longest_key, DWORD *longest_kind, DWORD *values, DWORD *longest_value, DWORD *longest_data, DWORD *security, DWORD *time);
IMPORT LONG WINAPI RegQueryInfoKeyW(HANDLE key, WCHAR *kind, DWORD *kind_size, DWORD *reserved, DWORD *keys, DWORD *longest_key, DWORD *longest_kind, DWORD *values, DWORD *longest_value, DWORD *longest_data, DWORD *security, DWORD *time);
IMPORT LONG WINAPI RegQueryValueA(HANDLE key, LPCSTR name, char *data, LONG *size);
IMPORT LONG WINAPI RegSetValueA(HANDLE key, LPCSTR name, DWORD type, LPCSTR data, DWORD size);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *made);

#define MARK 1234u
#define USER ((HANDLE)0x80000001u)
#define HOME "Software\\SakeRegMore"
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static unsigned char data[0x100];
static HANDLE home;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 誤りの答えと、変わっていれば最後のエラー。 */
static void answer(const char *name, LONG value) {
    DWORD error = GetLastError();
    put_value(name, (DWORD)value);
    if (error != MARK) {
        put_value(" last", error);
    }
    SetLastError(MARK);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[300];
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
    return wide;
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < sizeof data; i++) {
        data[i] = 0xCD;
    }
}

/* 触れた所までのバイト。 */
static void bytes(void) {
    static const char HEX[] = "0123456789abcdef";
    char text[2 * sizeof data + 1];
    DWORD end = sizeof data;
    DWORD i;
    while (end != 0 && data[end - 1] == 0xCD) {
        end--;
    }
    for (i = 0; i < end; i++) {
        text[2 * i] = HEX[data[i] >> 4];
        text[2 * i + 1] = HEX[data[i] & 15];
    }
    text[2 * end] = 0;
    put(" [");
    put(text);
    put("]");
}

static void prepare(void) {
    static const char *const KEYS[] = {"beta", "Alpha", "gamma\\inner\\deep", "\xE9"};
    static const unsigned char MULTIPLE[] = {'a', 0, 'b', 'c', 0, 0};
    static const DWORD NUMBER[2] = {0x12345678, 0x9ABCDEF0};
    HANDLE key;
    DWORD i;
    answer("create home", RegCreateKeyA(USER, HOME, &home));
    for (i = 0; i < COUNT(KEYS); i++) {
        answer(" key", RegCreateKeyA(home, KEYS[i], &key));
        RegCloseKey(key);
    }
    RegSetValueExA(home, "text", 0, 1, "hello", 6);
    RegSetValueExA(home, "open", 0, 1, "hello", 5);
    RegSetValueExA(home, "Expand", 0, 2, "%SAKEREG%!", 11);
    RegSetValueExA(home, "many", 0, 7, MULTIPLE, sizeof MULTIPLE);
    RegSetValueExA(home, "open many", 0, 7, MULTIPLE, 4);
    RegSetValueExA(home, "number", 0, 4, NUMBER, 4);
    RegSetValueExA(home, "short number", 0, 4, NUMBER, 3);
    RegSetValueExA(home, "wide number", 0, 11, NUMBER, 8);
    RegSetValueExA(home, "bytes", 0, 3, NUMBER, 7);
    RegSetValueExA(home, "nothing", 0, 0, NULL, 0);
    RegSetValueExA(home, "\xE9value", 0, 1, "\xE9", 2);
    SetEnvironmentVariableA("SAKEREG", "sake");
    put("\r\n");
    SetLastError(MARK);
}

static void enumerate(void) {
    static const DWORD SIZES[] = {0, 1, 5, 6, 0x40};
    DWORD index;
    DWORD i;
    for (index = 0; index < 6; index++) {
        for (i = 0; i < COUNT(SIZES); i++) {
            DWORD size = SIZES[i];
            DWORD time[2] = {0, 0};
            put_value("enum key", index);
            put_value(" size", size);
            clear();
            answer(" a", RegEnumKeyA(home, index, (char *)data, size));
            bytes();
            clear();
            answer(" w", RegEnumKeyW(home, index, (WCHAR *)(void *)data, size));
            bytes();
            clear();
            answer(" ex", RegEnumKeyExW(home, index, (WCHAR *)(void *)data, &size, NULL, NULL, NULL, time));
            bytes();
            put_value(" length", size);
            put_value(" timed", time[1] != 0);
            put("\r\n");
        }
    }
    for (index = 0; index < 13; index++) {
        for (i = 1; i < COUNT(SIZES); i++) {
            DWORD size = SIZES[i];
            DWORD type = 0xCDCDCDCDu;
            DWORD length = i == 4 ? 8 : 0xCDCD;
            put_value("enum value", index);
            put_value(" size", size);
            clear();
            answer(" w", RegEnumValueW(home, index, (WCHAR *)(void *)data, &size, NULL, &type, i == 4 ? data + 0x80 : NULL, &length));
            bytes();
            put_value(" length", size);
            put_value(" type", type);
            put_value(" data", length);
            put("\r\n");
        }
    }
    answer("enum null key", RegEnumKeyA(NULL, 0, (char *)data, 10));
    answer(" null name", RegEnumKeyA(home, 0, NULL, 10));
    put("\r\n");
}

static void information(HANDLE key, const char *name) {
    DWORD got[8];
    DWORD i;
    DWORD wide;
    for (wide = 0; wide < 2; wide++) {
        DWORD size = 5;
        for (i = 0; i < 8; i++) {
            got[i] = 0xCDCDCDCDu;
        }
        clear();
        put("info ");
        put(name);
        answer(wide ? " w" : " a", wide ? RegQueryInfoKeyW(key, (WCHAR *)(void *)data, &size, NULL, &got[0], &got[1], &got[2], &got[3], &got[4], &got[5], NULL, NULL) : RegQueryInfoKeyA(key, (char *)data, &size, NULL, &got[0], &got[1], &got[2], &got[3], &got[4], &got[5], NULL, NULL));
        put_value(" size", size);
        bytes();
        for (i = 0; i < 6; i++) {
            put(" ");
            put_hex(got[i]);
        }
        put("\r\n");
    }
}

static void plain_values(void) {
    static const char *const NAMES[] = {NULL, "", "beta", "made\\here", "none"};
    static const DWORD TYPES[] = {1, 2, 3, 4};
    LONG size;
    DWORD i;
    DWORD k;
    for (i = 0; i < 4; i++) {
        put_value("set value", i);
        for (k = 0; k < COUNT(TYPES); k++) {
            answer(" ", RegSetValueA(home, NAMES[i], TYPES[k], "value", k == 0 ? 0 : 99));
        }
        put("\r\n");
    }
    for (i = 0; i < COUNT(NAMES); i++) {
        for (size = 0; size < 9; size += 2) {
            LONG length = size;
            put_value("query value", i);
            put_value(" size", (DWORD)size);
            clear();
            answer(" a", RegQueryValueA(home, NAMES[i], (char *)data, &length));
            bytes();
            put_value(" length", (DWORD)length);
            length = size;
            answer(" null", RegQueryValueA(home, NAMES[i], NULL, &length));
            put_value(" length", (DWORD)length);
            put("\r\n");
        }
    }
    answer("query none set", RegQueryValueA(home, "Alpha", (char *)data, &size));
    put_value(" length", (DWORD)size);
    put("\r\n");
}

static void gets(void) {
    static const char *const VALUES[] = {"text", "open", "Expand", "many", "open many", "number", "short number", "wide number", "bytes", "nothing", "none", NULL, "\xE9value"};
    static const DWORD FLAGS[] = {0, 0xFFFF, 0x2, 0x4, 0x6, 0x8, 0x10, 0x18, 0x20, 0x40, 0x48, 0x1000FFFF, 0x10000002, 0x10000006, 0x2000FFFF, 0x3000FFFF, 0x1FFFF, 0x3FFFF, 0x80000002};
    static const DWORD SIZES[] = {0, 2, 6, 0x40};
    DWORD value;
    DWORD flag;
    DWORD i;
    for (value = 0; value < COUNT(VALUES); value++) {
        for (flag = 0; flag < COUNT(FLAGS); flag++) {
            DWORD size = 0x40;
            DWORD type = 0xCDCDCDCDu;
            put_value("get", value);
            put_value(" flags", FLAGS[flag]);
            clear();
            answer(" a", RegGetValueA(home, NULL, VALUES[value], FLAGS[flag], &type, data, &size));
            bytes();
            put_value(" size", size);
            put_value(" type", type);
            size = 0x40;
            clear();
            answer(" w", RegGetValueW(home, NULL, VALUES[value] == NULL ? NULL : widened(VALUES[value]), FLAGS[flag], &type, data, &size));
            bytes();
            put_value(" size", size);
            put("\r\n");
        }
        for (i = 0; i < COUNT(SIZES); i++) {
            DWORD size = SIZES[i];
            put_value("get", value);
            put_value(" room", size);
            clear();
            answer(" a", RegGetValueA(home, NULL, VALUES[value], 0xFFFF, NULL, data, &size));
            bytes();
            put_value(" size", size);
            size = SIZES[i];
            clear();
            answer(" zeroed", RegGetValueA(home, NULL, VALUES[value], 0x2000FFFF, NULL, data, &size));
            bytes();
            size = SIZES[i];
            answer(" null", RegGetValueA(home, NULL, VALUES[value], 0xFFFF, NULL, NULL, &size));
            put_value(" size", size);
            put("\r\n");
        }
    }
    {
        DWORD size = 0x40;
        clear();
        answer("get below", RegGetValueA(USER, HOME, "text", 0xFFFF, NULL, data, &size));
        bytes();
        answer(" no key", RegGetValueA(USER, HOME "\\none", "text", 0xFFFF, NULL, data, &size));
        put_value(" size", size);
        answer(" no size", RegGetValueA(home, NULL, "text", 0xFFFF, NULL, data, NULL));
        answer(" nothing", RegGetValueA(home, NULL, "text", 0xFFFF, NULL, NULL, NULL));
        put("\r\n");
    }
}

static void deletes(void) {
    HANDLE inner;
    HANDLE again;
    answer("delete value", RegDeleteValueW(home, widened("text")));
    answer(" again", RegDeleteValueW(home, widened("text")));
    answer(" default", RegDeleteValueW(home, NULL));
    answer(" default again", RegDeleteValueW(home, NULL));
    put("\r\n");
    answer("delete parent", RegDeleteKeyExA(home, "gamma", 0, 0));
    answer(" none", RegDeleteKeyExA(home, "none", 0, 0));
    answer(" null", RegDeleteKeyExA(home, NULL, 0, 0));
    answer(" empty", RegDeleteKeyExA(home, "", 0, 1));
    answer(" reserved", RegDeleteKeyExA(home, "beta", 0, 1));
    answer(" access", RegDeleteKeyExW(home, widened("Alpha"), 0x100, 0));
    answer(" both", RegDeleteKeyExW(home, widened("made\\here"), 0x300, 0));
    answer(" plain", RegDeleteKeyExW(home, widened("made\\here"), 0x20019, 0));
    put("\r\n");
    answer("delete opened", RegOpenKeyW(home, widened("gamma\\inner"), &inner));
    answer(" child", RegDeleteKeyExA(inner, "deep", 0, 0));
    answer(" itself", RegDeleteKeyExA(inner, "", 0, 0));
    information(inner, "deleted");
    answer("delete after set", RegSetValueExA(inner, "x", 0, 1, "", 1));
    answer(" after open", RegOpenKeyW(inner, NULL, &again));
    answer(" after create", RegCreateKeyA(inner, "y", &again));
    answer(" after enum", RegEnumKeyA(inner, 0, (char *)data, 10));
    answer(" after delete", RegDeleteKeyExA(inner, "", 0, 0));
    answer(" close", RegCloseKey(inner));
    answer(" gone", RegOpenKeyW(home, widened("gamma\\inner"), &inner));
    put("\r\n");
    RegCreateKeyA(home, "tree\\one\\two", &inner);
    RegCloseKey(inner);
    RegCreateKeyA(home, "tree\\three", &inner);
    RegSetValueExA(inner, "x", 0, 1, "", 1);
    RegCloseKey(inner);
    SetLastError(MARK);
    answer("tree none", RegDeleteTreeA(home, "none"));
    answer(" below", RegDeleteTreeA(home, "tree"));
    answer(" gone", RegOpenKeyExA(home, "tree", 0, 0x20019, &inner));
    answer(" itself", RegDeleteTreeW(home, NULL));
    put("\r\n");
    information(home, "emptied");
    answer("tree close", RegCloseKey(home));
    answer(" last", RegDeleteKeyA(USER, HOME));
    put("\r\n");
}

void entry(void) {
    HANDLE key;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regmore: start\r\n");
    SetLastError(MARK);
    RegDeleteTreeA(USER, HOME);
    SetLastError(MARK);
    prepare();
    enumerate();
    information(home, "home");
    RegOpenKeyExA(home, "beta", 0, 0x20019, &key);
    information(key, "beta");
    RegCloseKey(key);
    information(NULL, "null");
    plain_values();
    gets();
    deletes();
    put("regmore: end\r\n");
    ExitProcess(42);
}
