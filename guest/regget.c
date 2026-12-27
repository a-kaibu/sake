/*
 * レジストリの値を型を絞って読む関数の縦断シナリオ (advapi32 の RegGetValueA・RegGetValueW)。
 *
 * HKEY_CURRENT_USER\Software\SakeRegGet の下だけを使い、終わりに消す。答え (0 が成功) と、入れ物の触れた所までの
 * バイトを書く (触れていない所は 0xCD のまま)。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, char *class_name, DWORD options, DWORD access, const void *security, HANDLE *made, DWORD *disposition);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegDeleteTreeA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegGetValueA(HANDLE key, LPCSTR subkey, LPCSTR value, DWORD flags, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegGetValueW(HANDLE key, const WCHAR *subkey, const WCHAR *value, DWORD flags, DWORD *type, void *data, DWORD *size);

#define MARK 1234u
#define UNSET 0xCDCDCDCDu
#define USER ((HANDLE)0x80000001u)
#define HOME "Software\\SakeRegGet"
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

static const WCHAR *widened(const char *text) {
    static WCHAR wide[64];
    DWORD i;
    if (text == NULL) {
        return NULL;
    }
    for (i = 0; text[i] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
    return wide;
}

static const char *const VALUES[] = {"text", "open", "empty", "expand", "many", "number", "short number", "quad", "bytes", "four", "nothing", "none", NULL};

static void prepare(void) {
    static const unsigned char MULTIPLE[] = {'a', 0, 'b', 'c', 0, 0};
    static const DWORD NUMBER[2] = {0x12345678, 0x9ABCDEF0};
    HANDLE key;
    RegSetValueExA(home, "text", 0, 1, "hello", 6);
    RegSetValueExA(home, "open", 0, 1, "hello", 5);
    RegSetValueExA(home, "empty", 0, 1, "", 0);
    RegSetValueExA(home, "expand", 0, 2, "<%SAKEREG%>", 12);
    RegSetValueExA(home, "many", 0, 7, MULTIPLE, sizeof MULTIPLE);
    RegSetValueExA(home, "number", 0, 4, NUMBER, 4);
    RegSetValueExA(home, "short number", 0, 4, NUMBER, 3);
    RegSetValueExA(home, "quad", 0, 11, NUMBER, 8);
    RegSetValueExA(home, "bytes", 0, 3, NUMBER, 7);
    RegSetValueExA(home, "four", 0, 3, NUMBER, 4);
    RegSetValueExA(home, "nothing", 0, 0, NULL, 0);
    RegSetValueExA(home, NULL, 0, 1, "d", 2);
    RegCreateKeyExA(home, "sub", 0, NULL, 0, 0x02000000u, NULL, &key, NULL);
    RegSetValueExA(key, "text", 0, 1, "below", 6);
    RegCloseKey(key);
    SetEnvironmentVariableA("SAKEREG", "sake");
    SetLastError(MARK);
}

static void get(HANDLE key, const char *subkey, const char *value, DWORD flags, void *into, DWORD room, int wide) {
    DWORD size = room;
    DWORD type = UNSET;
    clear();
    if (wide) {
        static WCHAR path[64];
        const WCHAR *below = widened(subkey);
        DWORD i = 0;
        if (below != NULL) {
            for (i = 0; below[i] != 0; i++) {
                path[i] = below[i];
            }
            path[i] = 0;
        }
        result(" w", RegGetValueW(key, subkey == NULL ? NULL : path, widened(value), flags, &type, into, &size));
    } else {
        result(" a", RegGetValueA(key, subkey, value, flags, &type, into, &size));
    }
    bytes(0, 0x40);
    number("size", size);
    number("type", type);
}

static void flags_rows(void) {
    static const DWORD FLAGS[] = {0, 0xFFFF, 0x1, 0x2, 0x4, 0x6, 0x8, 0x10, 0x18, 0x20, 0x40, 0x48, 0x10000002, 0x10000004, 0x10000006, 0x1000FFFF, 0x2000FFFF, 0x20000002, 0x30000000u | 0x10, 0x1FFFF, 0x2FFFF, 0x3FFFF, 0x8000FFFFu, 0x0100FFFF};
    DWORD value;
    DWORD flag;
    for (value = 0; value < COUNT(VALUES); value++) {
        for (flag = 0; flag < COUNT(FLAGS); flag++) {
            put("get");
            number("v", value);
            number("flags", FLAGS[flag]);
            get(home, NULL, VALUES[value], FLAGS[flag], data, 0x40, 0);
            get(home, NULL, VALUES[value], FLAGS[flag], data, 0x40, 1);
            put("\r\n");
        }
    }
}

static void room_rows(void) {
    static const DWORD SIZES[] = {0, 2, 6, 7, 0x40};
    DWORD value;
    DWORD i;
    for (value = 0; value < COUNT(VALUES); value++) {
        for (i = 0; i < COUNT(SIZES); i++) {
            put("room");
            number("v", value);
            number("room", SIZES[i]);
            get(home, NULL, VALUES[value], 0xFFFF, data, SIZES[i], 0);
            get(home, NULL, VALUES[value], 0x2000FFFFu, data, SIZES[i], 0);
            get(home, NULL, VALUES[value], 0xFFFF, data, SIZES[i], 1);
            put("\r\n");
        }
        put("nodata");
        number("v", value);
        get(home, NULL, VALUES[value], 0xFFFF, NULL, 0, 0);
        get(home, NULL, VALUES[value], 0xFFFF, NULL, 0, 1);
        put("\r\n");
    }
}

/*
 * 終わりの 0 が足りない文字列と、展開すると伸びる REG_EXPAND_SZ。入れ物の大きさを 1 つずつ変えて、足りる大きさと
 * 答える大きさを測る。
 */
static const char *const EDGES[] = {"wider", "open wider", "open many", "half many", "empty many", "empty wider", "doubled", "split"};

static void prepare_edges(void) {
    RegSetValueExA(home, "wider", 0, 2, "%SAKELONG%", 11);
    RegSetValueExA(home, "open wider", 0, 2, "%SAKELONG%", 10);
    RegSetValueExA(home, "open many", 0, 7, "a\0bc", 4);
    RegSetValueExA(home, "half many", 0, 7, "a\0bc", 5);
    RegSetValueExA(home, "empty many", 0, 7, "", 0);
    RegSetValueExA(home, "empty wider", 0, 2, "", 0);
    RegSetValueExA(home, "doubled", 0, 1, "a\0", 3);
    RegSetValueExA(home, "split", 0, 1, "ab\0cd", 5);
    SetEnvironmentVariableA("SAKELONG", "0123456789012345");
    SetLastError(MARK);
}

static void edge_rows(void) {
    static const DWORD SIZES[] = {0, 1, 2, 4, 5, 6, 7, 8, 10, 11, 12, 16, 17, 18, 22, 32, 34, 36, 0x40};
    static const DWORD OTHERS[] = {0, 4, 0x40};
    DWORD value;
    DWORD i;
    for (value = 0; value < COUNT(EDGES); value++) {
        for (i = 0; i < COUNT(SIZES); i++) {
            put("edge");
            number("v", value);
            number("room", SIZES[i]);
            get(home, NULL, EDGES[value], 0xFFFF, data, SIZES[i], 0);
            get(home, NULL, EDGES[value], 0xFFFF, data, SIZES[i], 1);
            put("\r\n");
        }
        put("edge nodata");
        number("v", value);
        get(home, NULL, EDGES[value], 0xFFFF, NULL, 0, 0);
        get(home, NULL, EDGES[value], 0xFFFF, NULL, 0, 1);
        get(home, NULL, EDGES[value], 0x1000FFFFu, NULL, 0, 0);
        get(home, NULL, EDGES[value], 0x1000FFFFu, NULL, 0, 1);
        put("\r\n");
        for (i = 0; i < COUNT(OTHERS); i++) {
            put("edge dword only");
            number("v", value);
            number("room", OTHERS[i]);
            get(home, NULL, EDGES[value], 0x10, data, OTHERS[i], 0);
            get(home, NULL, EDGES[value], 0x20000010u, data, OTHERS[i], 1);
            put("\r\n");
        }
        put("edge raw");
        number("v", value);
        get(home, NULL, EDGES[value], 0x1000FFFFu, data, 0x40, 0);
        get(home, NULL, EDGES[value], 0x1000FFFFu, data, 0x40, 1);
        put("\r\n");
    }
    put("edge places");
    get(home, NULL, "missing", 0xFFFF, NULL, 0x40, 0);
    get((HANDLE)0x5A5A5A5Au, "sub", "text", 0xFFFF, data, 0x40, 0);
    get((HANDLE)0x5A5A5A5Au, NULL, "text", 0xFFFF, NULL, 0x40, 0);
    get(home, NULL, "text", 0, data, 0x40, 0);
    get(home, NULL, "text", 0x20000000u, data, 0x40, 0);
    get(home, "none", "text", 0x2000FFFFu, data, 0x40, 0);
    put("\r\n");
}

/* RRF_RT_DWORD (0x18) と RRF_RT_QWORD (0x48) が、REG_BINARY などの長さをどう見るか。 */
static void width_rows(void) {
    static const DWORD LENGTHS[] = {0, 3, 4, 5, 7, 8, 9};
    static const DWORD KINDS[] = {3, 4, 11};
    static const DWORD FLAGS[] = {0x08, 0x10, 0x18, 0x40, 0x48, 0x58, 0xFFFF, 0x20000018u};
    static const unsigned char CONTENTS[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    DWORD kind;
    DWORD length;
    DWORD flag;
    for (kind = 0; kind < COUNT(KINDS); kind++) {
        for (length = 0; length < COUNT(LENGTHS); length++) {
            RegSetValueExA(home, "width", 0, KINDS[kind], CONTENTS, LENGTHS[length]);
            SetLastError(MARK);
            for (flag = 0; flag < COUNT(FLAGS); flag++) {
                put("width");
                number("type", KINDS[kind]);
                number("length", LENGTHS[length]);
                number("flags", FLAGS[flag]);
                get(home, NULL, "width", FLAGS[flag], data, 0x40, 0);
                get(home, NULL, "width", FLAGS[flag], data, 2, 0);
                get(home, NULL, "width", FLAGS[flag], NULL, 0, 0);
                put("\r\n");
            }
        }
    }
}

static void places(void) {
    DWORD size = 0x40;
    DWORD wide;
    for (wide = 0; wide < 2; wide++) {
        put("places");
        number("wide", wide);
        get(home, "sub", "text", 0xFFFF, data, 0x40, (int)wide);
        get(home, "", "text", 0xFFFF, data, 0x40, (int)wide);
        get(home, "none", "text", 0xFFFF, data, 0x40, (int)wide);
        get(USER, HOME, "text", 0xFFFF, data, 0x40, (int)wide);
        get((HANDLE)0x5A5A5A5Au, NULL, "text", 0xFFFF, data, 0x40, (int)wide);
        get(home, NULL, "", 0xFFFF, data, 0x40, (int)wide);
        put("\r\n");
    }
    put("receivers");
    result(" nosize", RegGetValueA(home, NULL, "text", 0xFFFF, NULL, data, NULL));
    result(" nothing", RegGetValueA(home, NULL, "text", 0xFFFF, NULL, NULL, NULL));
    result(" notype", RegGetValueA(home, NULL, "text", 0xFFFF, NULL, data, &size));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regget: start\r\n");
    RegDeleteTreeA(USER, HOME);
    RegCreateKeyExA(USER, HOME, 0, NULL, 0, 0x02000000u, NULL, &home, NULL);
    prepare();
    flags_rows();
    room_rows();
    places();
    prepare_edges();
    edge_rows();
    width_rows();
    RegCloseKey(home);
    RegDeleteTreeA(USER, HOME);
    put("regget: end\r\n");
    ExitProcess(42);
}
