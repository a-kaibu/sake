/*
 * 地域の名前の形の縦断シナリオ (kernel32 の LocaleNameToLCID)。表に無い名前のどれが正しい形で、どの別の書き方が番号のある地域に
 * なるかを、名前を組み立てて調べる。
 *
 * - `shape`: 部分の見本を `-` と `_` で繋いだ名前。`+` は番号の無い地域 (0x1000)、`.` は ERROR_INVALID_PARAMETER、`#` は番号のある地域。
 * - `alias`: 列挙した地域の名前の書き換え (文字の種類を足す・並べ方を -u-co- で書く・区切りを変える) で、番号のある地域になったもの。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef BOOL(WINAPI *LOCALE_ENUMPROCEX)(const WCHAR *name, DWORD flags, DWORD lparam);

IMPORT DWORD WINAPI LocaleNameToLCID(const WCHAR *name, DWORD flags);
IMPORT BOOL WINAPI EnumSystemLocalesEx(LOCALE_ENUMPROCEX proc, DWORD flags, DWORD lparam, void *reserved);

#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static WCHAR built[512];
static DWORD filled;

static void start(void) {
    filled = 0;
    built[0] = 0;
}

static void add(const char *text) {
    for (; *text != 0; text++) {
        built[filled++] = (unsigned char)*text;
    }
    built[filled] = 0;
}

static void add_wide(const WCHAR *text, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        built[filled++] = text[i];
    }
    built[filled] = 0;
}

static void put_built(void) {
    static char narrow[512];
    DWORD i;
    for (i = 0; built[i] != 0; i++) {
        narrow[i] = built[i] < 0x80 ? (char)built[i] : '?';
    }
    narrow[i] = 0;
    put(narrow);
}

static char mark(void) {
    DWORD id = LocaleNameToLCID(built, 0);
    return id == 0 ? '.' : id == 0x1000 ? '+' : '#';
}

static const char *const PARTS[] = {"q", "1", "qq", "q2", "12", "qqx", "12q", "123", "qqxz", "1abc", "1234", "qqxzv", "12345", "abcdefgh", "abcdefghi"};

/* 部分を三つまで並べた名前。行は初めの部分と区切り、欄は二つ目 (無しから) と三つ目 (無しから)。 */
static void shapes(void) {
    static const char *const JOINS[] = {"--", "-_", "_-", "__"};
    static char row[16 * 16 + 16];
    DWORD j;
    DWORD one;
    DWORD two;
    DWORD three;
    for (j = 0; j < COUNT(JOINS); j++) {
        for (one = 0; one < COUNT(PARTS); one++) {
            DWORD at = 0;
            char first[2] = {0, 0};
            char second[2] = {0, 0};
            first[0] = JOINS[j][0];
            second[0] = JOINS[j][1];
            for (two = 0; two < COUNT(PARTS); two++) {
                for (three = 0; three <= COUNT(PARTS); three++) {
                    start();
                    add(PARTS[one]);
                    add(first);
                    add(PARTS[two]);
                    if (three != 0) {
                        add(second);
                        add(PARTS[three - 1]);
                    }
                    row[at++] = mark();
                }
                row[at++] = ' ';
            }
            row[at - 1] = 0;
            put("shape [");
            put(PARTS[one]);
            put("] ");
            put(JOINS[j]);
            put(" ");
            put(row);
            put("\r\n");
        }
    }
}

/* 四つの部分の名前。 */
static void longer(void) {
    static const char *const HEADS[] = {"qq-xz", "qq-123", "qq-qqxz", "qq-1abc", "qq-q", "q-q", "q-xz", "qqx-qqxz", "qq-x", "qq-u", "x-qq", "qq-qqx"};
    static char row[16 * 16 + 16];
    DWORD head;
    DWORD three;
    DWORD four;
    for (head = 0; head < COUNT(HEADS); head++) {
        DWORD at = 0;
        for (three = 0; three < COUNT(PARTS); three++) {
            for (four = 0; four <= COUNT(PARTS); four++) {
                start();
                add(HEADS[head]);
                add("-");
                add(PARTS[three]);
                if (four != 0) {
                    add("-");
                    add(PARTS[four - 1]);
                }
                row[at++] = mark();
            }
            row[at++] = ' ';
        }
        row[at - 1] = 0;
        put("longer [");
        put(HEADS[head]);
        put("] ");
        put(row);
        put("\r\n");
    }
    /* 名前の長さの上限。 */
    for (head = 78; head < 92; head++) {
        start();
        add("qq-XZ");
        while (filled < head) {
            built[filled] = filled % 9 == 5 ? '-' : 'a';
            filled++;
        }
        if (built[filled - 1] == '-') {
            built[filled - 1] = 'a';
        }
        built[filled] = 0;
        put_hex(filled);
        put(" limit ");
        {
            char text[2] = {0, 0};
            text[0] = mark();
            put(text);
        }
        put("\r\n");
    }
    /* 一つずつの単位。 */
    {
        DWORD unit;
        for (unit = 0; unit < 0x80; unit++) {
            char text[2] = {0, 0};
            start();
            add("qq-X");
            built[filled++] = (WCHAR)(unit == 0 ? 0x17F : unit);
            built[filled] = 0;
            text[0] = mark();
            put(text);
        }
        put("\r\n");
    }
}

static DWORD listed;

static void alias(DWORD plain) {
    DWORD id = LocaleNameToLCID(built, 0);
    DWORD neutral;
    if (id == 0 || id == 0x1000) {
        return;
    }
    neutral = LocaleNameToLCID(built, 0x08000000u);
    put("alias [");
    put_built();
    put("] ");
    put_hex(id);
    put(" ");
    put_hex(neutral);
    put(id == plain ? " same\r\n" : "\r\n");
}

static BOOL WINAPI each(const WCHAR *name, DWORD flags, DWORD lparam) {
    static const char *const SCRIPTS[] = {"Latn", "Cyrl", "Arab", "Hans", "Hant", "Deva", "Tfng", "Jpan", "Kore"};
    static const char *const ORDERS[] = {"phonebk", "trad", "stroke", "pinyin", "zhuyin", "unihan", "big5han", "gb2312", "radical", "technical", "modern", "mathan", "standard", "search", "tradnl", "phoneb", "radstr", "pronun", "technl"};
    DWORD size = 0;
    DWORD cut = 0;
    DWORD i;
    DWORD plain;
    (void)flags;
    (void)lparam;
    for (; name[size] != 0; size++) {
        if (cut == 0 && (name[size] == '-' || name[size] == '_')) {
            cut = size;
        }
    }
    if (size == 0) {
        return TRUE;
    }
    listed++;
    plain = LocaleNameToLCID(name, 0);
    /* 番号のある地域の番号。 */
    if (plain != 0x1000) {
        put("listed [");
        start();
        add_wide(name, size);
        put_built();
        put("] ");
        put_hex(plain);
        put(" ");
        put_hex(LocaleNameToLCID(name, 0x08000000u));
        put("\r\n");
    }
    for (i = 0; i < COUNT(SCRIPTS); i++) {
        start();
        add_wide(name, cut == 0 ? size : cut);
        add("-");
        add(SCRIPTS[i]);
        if (cut != 0) {
            add_wide(name + cut, size - cut);
        }
        alias(plain);
    }
    for (i = 0; i < COUNT(ORDERS); i++) {
        start();
        add_wide(name, size);
        add("-u-co-");
        add(ORDERS[i]);
        alias(plain);
        start();
        add_wide(name, size);
        add("-");
        add(ORDERS[i]);
        alias(plain);
    }
    /* 後ろに続く部分。 */
    start();
    add_wide(name, size);
    add("-x-a");
    alias(plain);
    start();
    add_wide(name, size);
    add("-u-ca-gregory");
    alias(plain);
    if (cut != 0) {
        start();
        add_wide(name, size);
        for (i = 0; i < size; i++) {
            if (built[i] == '-') {
                built[i] = '_';
            }
        }
        if (LocaleNameToLCID(built, 0) != plain) {
            put("joined [");
            put_built();
            put("] ");
            put_hex(LocaleNameToLCID(built, 0));
            put("\r\n");
        }
    }
    return TRUE;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localeform: start\r\n");
    shapes();
    longer();
    EnumSystemLocalesEx(each, 3, 0, NULL);
    put_hex(listed);
    put(" names\r\nlocaleform: end\r\n");
    ExitProcess(42);
}
