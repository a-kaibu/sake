/*
 * レジストリの列挙の縦断シナリオ (advapi32 の RegEnumKeyA・RegEnumKeyW・RegEnumKeyExA・RegEnumKeyExW・RegEnumValueA・
 * RegEnumValueW)。
 *
 * HKEY_CURRENT_USER\Software\SakeRegEnum の下だけを使い、終わりに消す。答え (0 が成功) と、入れ物の触れた所までの
 * バイトを書く (触れていない所は 0xCD のまま)。最後に書いた時刻は、書かず、前後の時刻との大小だけを書く。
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
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteTreeA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegDeleteValueA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegEnumKeyA(HANDLE key, DWORD index, void *name, DWORD size);
IMPORT LONG WINAPI RegEnumKeyW(HANDLE key, DWORD index, void *name, DWORD size);
IMPORT LONG WINAPI RegEnumKeyExA(HANDLE key, DWORD index, void *name, DWORD *size, DWORD *reserved, void *kind, DWORD *kind_size, TIME *time);
IMPORT LONG WINAPI RegEnumKeyExW(HANDLE key, DWORD index, void *name, DWORD *size, DWORD *reserved, void *kind, DWORD *kind_size, TIME *time);
IMPORT LONG WINAPI RegEnumValueA(HANDLE key, DWORD index, void *name, DWORD *size, DWORD *reserved, DWORD *type, void *data, DWORD *data_size);
IMPORT LONG WINAPI RegEnumValueW(HANDLE key, DWORD index, void *name, DWORD *size, DWORD *reserved, DWORD *type, void *data, DWORD *data_size);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u
#define UNSET 0xCDCDCDCDu
#define USER ((HANDLE)0x80000001u)
#define HOME "Software\\SakeRegEnum"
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

static unsigned long long ticks(TIME time) {
    return ((unsigned long long)time.high << 32) | time.low;
}

static void prepare(void) {
    static const char *const KEYS[] = {"beta", "Alpha", "gamma\\inner"};
    static const DWORD NUMBER = 0x12345678;
    HANDLE key;
    DWORD i;
    for (i = 0; i < COUNT(KEYS); i++) {
        RegCreateKeyA(home, KEYS[i], &key);
        RegCloseKey(key);
    }
    RegSetValueExA(home, "text", 0, 1, "hello", 6);
    RegSetValueExA(home, "open", 0, 1, "hello", 5);
    RegSetValueExA(home, "Expand", 0, 2, "%X%!", 5);
    RegSetValueExA(home, "number", 0, 4, &NUMBER, 4);
    RegSetValueExA(home, "bytes", 0, 3, "abc", 3);
    RegSetValueExA(home, "nothing", 0, 3, "", 0);
    RegSetValueExA(home, NULL, 0, 1, "d", 2);
    SetLastError(MARK);
}

static void keys(void) {
    static const DWORD SIZES[] = {0, 1, 4, 5, 6, 0x20};
    DWORD index;
    DWORD i;
    for (index = 0; index < 4; index++) {
        for (i = 0; i < COUNT(SIZES); i++) {
            DWORD size = SIZES[i];
            TIME time = {UNSET, UNSET};
            put("key");
            number("i", index);
            number("room", size);
            clear();
            result(" a", RegEnumKeyA(home, index, data, size));
            bytes(0, sizeof data);
            clear();
            result(" w", RegEnumKeyW(home, index, data, size));
            bytes(0, sizeof data);
            put("\r\n");
            put("keyex");
            number("i", index);
            number("room", size);
            clear();
            result(" a", RegEnumKeyExA(home, index, data, &size, NULL, NULL, NULL, &time));
            bytes(0, sizeof data);
            number("length", size);
            number("timed", time.high != UNSET);
            size = SIZES[i];
            clear();
            result(" w", RegEnumKeyExW(home, index, data, &size, NULL, NULL, NULL, NULL));
            bytes(0, sizeof data);
            number("length", size);
            put("\r\n");
        }
    }
}

static DWORD fault_code;
static int fault_wide;
static int fault_case;
static LONG fault_answer;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    fault_code = record->code;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* 名前か長さの受け取り先の無い呼び出し。 */
static void call_faulting(void) {
    DWORD size = 0x20;
    DWORD length = 0x40;
    void *name = fault_case == 0 || fault_case == 2 ? NULL : data;
    DWORD *room = fault_case == 1 || fault_case == 3 ? NULL : &size;
    if (fault_case < 2) {
        fault_answer = (fault_wide ? RegEnumKeyExW : RegEnumKeyExA)(home, 0, name, room, NULL, NULL, NULL, NULL);
    } else {
        fault_answer = (fault_wide ? RegEnumValueW : RegEnumValueA)(home, 0, name, room, NULL, NULL, NULL, &length);
    }
}

static void faulting(const char *what, int wide, int which) {
    Registration frame;
    fault_wide = wide;
    fault_case = which;
    put(what);
    number("wide", (DWORD)wide);
    if (attempt(&frame, on_fault, call_faulting) != 0) {
        number("raised", fault_code);
        SetLastError(MARK);
    } else {
        result(" r", fault_answer);
    }
    put("\r\n");
}

static void keyex_receivers(void) {
    DWORD size;
    DWORD kind;
    DWORD reserved = 0;
    DWORD wide;
    for (wide = 0; wide < 2; wide++) {
        put("classes");
        number("wide", wide);
        size = 0x20;
        kind = 8;
        clear();
        result(" class", (wide ? RegEnumKeyExW : RegEnumKeyExA)(home, 0, data, &size, NULL, data + 0x40, &kind, NULL));
        bytes(0x40, 0x40);
        number("classlength", kind);
        size = 0x20;
        kind = 0;
        clear();
        result(" noroom", (wide ? RegEnumKeyExW : RegEnumKeyExA)(home, 0, data, &size, NULL, data + 0x40, &kind, NULL));
        bytes(0x40, 0x40);
        bytes(0, 0x40);
        number("length", size);
        number("classlength", kind);
        size = 0x20;
        kind = 8;
        result(" lengthonly", (wide ? RegEnumKeyExW : RegEnumKeyExA)(home, 0, data, &size, NULL, NULL, &kind, NULL));
        number("classlength", kind);
        size = 0x20;
        result(" reserved", (wide ? RegEnumKeyExW : RegEnumKeyExA)(home, 0, data, &size, &reserved, NULL, NULL, NULL));
        put("\r\n");
        faulting("keyex noname", (int)wide, 0);
        faulting("keyex nolength", (int)wide, 1);
    }
}

static void value_row(DWORD index, DWORD room, int how, int wide) {
    DWORD size = room;
    DWORD type = UNSET;
    DWORD length = how == 0 ? 0xCDCD : how == 1 ? 8 : 0x40;
    put("value");
    number("wide", (DWORD)wide);
    number("i", index);
    number("room", room);
    number("how", (DWORD)how);
    clear();
    result(" r", (wide ? RegEnumValueW : RegEnumValueA)(home, index, data, &size, NULL, &type, how == 0 ? NULL : data + 0x40, &length));
    bytes(0, 0x40);
    bytes(0x40, 0x40);
    number("length", size);
    number("type", type);
    number("data", length);
    put("\r\n");
}

static void values(void) {
    static const DWORD SIZES[] = {0, 1, 4, 5, 0x20};
    DWORD wide;
    DWORD index;
    DWORD i;
    DWORD size;
    DWORD length;
    DWORD reserved = 0;
    int how;
    for (wide = 0; wide < 2; wide++) {
        for (index = 0; index < 8; index++) {
            for (i = 0; i < COUNT(SIZES); i++) {
                value_row(index, SIZES[i], 0, (int)wide);
            }
            for (how = 1; how < 3; how++) {
                value_row(index, 0x20, how, (int)wide);
            }
        }
        put("receivers");
        number("wide", wide);
        size = 0x20;
        result(" bare", (wide ? RegEnumValueW : RegEnumValueA)(home, 0, data, &size, NULL, NULL, NULL, NULL));
        number("length", size);
        size = 0x20;
        result(" nodatasize", (wide ? RegEnumValueW : RegEnumValueA)(home, 0, data, &size, NULL, NULL, data + 0x40, NULL));
        size = 0x20;
        length = 0x40;
        result(" reserved", (wide ? RegEnumValueW : RegEnumValueA)(home, 0, data, &size, &reserved, NULL, NULL, &length));
        put("\r\n");
        faulting("value noname", (int)wide, 2);
        faulting("value nolength", (int)wide, 3);
    }
}

static void rights(void) {
    static const DWORD ACCESSES[] = {0x20019, 0x0001, 0x0002, 0x0008};
    DWORD i;
    HANDLE key;
    DWORD size;
    for (i = 0; i < COUNT(ACCESSES); i++) {
        RegOpenKeyExA(home, NULL, 0, ACCESSES[i], &key);
        SetLastError(MARK);
        put("rights");
        number("access", ACCESSES[i]);
        result(" key", RegEnumKeyA(key, 0, data, 0x20));
        size = 0x20;
        result(" value", RegEnumValueA(key, 0, data, &size, NULL, NULL, NULL, NULL));
        result(" keyend", RegEnumKeyA(key, 9, data, 0x20));
        put("\r\n");
        RegCloseKey(key);
    }
    put("handles");
    result(" bad", RegEnumKeyA((HANDLE)0x5A5A5A5Au, 0, data, 0x20));
    result(" null", RegEnumKeyA(NULL, 0, data, 0x20));
    size = 0x20;
    result(" value", RegEnumValueA(NULL, 0, data, &size, NULL, NULL, NULL, NULL));
    put("\r\n");
}

/* home の下の `t` の最後に書いた時刻。`t` は home の一番後ろに並ぶ。 */
static unsigned long long written(void) {
    DWORD size = 0x20;
    TIME time = {0, 0};
    RegEnumKeyExA(home, 3, data, &size, NULL, NULL, NULL, &time);
    return ticks(time);
}

static unsigned long long now(void) {
    unsigned long long time;
    GetSystemTimeAsFileTime(&time);
    return time;
}

static void moved(const char *name, unsigned long long *last) {
    unsigned long long time = written();
    put(" ");
    put(name);
    put(time > *last ? "=later" : time == *last ? "=same" : "=earlier");
    *last = time;
    Sleep(50);
}

static void times(void) {
    HANDLE key;
    HANDLE below;
    unsigned long long before;
    unsigned long long after;
    unsigned long long last;
    before = now();
    Sleep(50);
    RegCreateKeyA(home, "t", &key);
    Sleep(50);
    after = now();
    last = written();
    put("time");
    put(before <= last && last <= after ? " created=inside" : " created=outside");
    Sleep(50);
    RegSetValueExA(key, "v", 0, 1, "a", 2);
    moved("set", &last);
    RegDeleteValueA(key, "none");
    moved("missingvalue", &last);
    RegDeleteValueA(key, "v");
    moved("deletevalue", &last);
    RegCreateKeyA(key, "below", &below);
    moved("create", &last);
    RegSetValueExA(below, "v", 0, 1, "a", 2);
    moved("setbelow", &last);
    RegCloseKey(below);
    RegCreateKeyA(key, "below", &below);
    RegCloseKey(below);
    moved("open", &last);
    RegDeleteKeyA(key, "below");
    moved("delete", &last);
    RegDeleteTreeA(key, NULL);
    moved("emptytree", &last);
    put("\r\n");
    RegCloseKey(key);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regenum: start\r\n");
    RegDeleteTreeA(USER, HOME);
    RegCreateKeyA(USER, HOME, &home);
    prepare();
    keys();
    keyex_receivers();
    values();
    rights();
    times();
    RegCloseKey(home);
    RegDeleteTreeA(USER, HOME);
    put("regenum: end\r\n");
    ExitProcess(42);
}
