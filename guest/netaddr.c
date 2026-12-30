/*
 * ws2_32 のバイト順と IPv4 の住所の文字列 (htonl・htons・ntohl・ntohs・inet_addr・inet_ntoa・WSASetLastError)。
 *
 * - order.<値>: 四つのバイト順の関数の答え (WSAStartup の前)。u_short を受け取る htons・ntohs には 32 ビットの語を渡し、
 *   上位の 16 ビットが答えに出るかも見る。
 * - g<番号>=<文字列> <答え>: inet_addr を、7 つの字 (`0` `1` `9` `x` `.` `a` 空白) を長さ 0 から 4 まで並べた全ての文字列
 *   (2801 個) に通す格子。続く e<番号> は手で選んだ文字列 (桁あふれ、部品ごとの上限、終わりの字)。
 * - space.<字>: "1.2.3.4" の後と前に 0x01 から 0xFF までの一字を置いた inet_addr の、答えが 1.2.3.4 になる字の一覧。
 * - ordinal.<名前>: ORDINALS の序数の GetProcAddress が名前の GetProcAddress と同じ番地か。
 * - ntoa.*: inet_ntoa の文字列と、二度目の呼び出しが同じ入れ物を返すか、別のスレッドが別の入れ物を返すか。
 *
 * 文字列の空白は `_`、0x21-0x7e でない字と `_`・`%` は `%<16 進>` で書く。各呼び出しの前に最後のエラーを 1234 にし、変わっていれば
 * `!<16 進>` を足す。
 */
#include "out.h"

typedef struct {
    unsigned short version;
    unsigned char rest[400];
} WSADATA;

IMPORT int WINAPI WSAStartup(unsigned short version, WSADATA *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT DWORD WINAPI htonl(DWORD value);
IMPORT DWORD WINAPI ntohl(DWORD value);
IMPORT DWORD WINAPI htons(DWORD value);
IMPORT DWORD WINAPI ntohs(DWORD value);
IMPORT DWORD WINAPI inet_addr(const char *text);
IMPORT char *WINAPI inet_ntoa(DWORD address);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u
#define SYMBOLS 7u
#define LONGEST 4u

static const char ALPHABET[SYMBOLS] = {'0', '1', '9', 'x', '.', 'a', ' '};

static const char *const EXTRA[] = {
    "127.0.0.1",
    "192.168.1.255",
    "255.255.255.255",
    "256.1.1.1",
    "1.256.1.1",
    "1.1.256.1",
    "1.1.1.256",
    "1.2.3.4.5",
    "1.2.3.4.",
    "1.2.3.",
    "1.2.65535",
    "1.2.65536",
    "1.256.1",
    "256.2.1",
    "1.16777215",
    "1.16777216",
    "256.1",
    "4294967295",
    "4294967296",
    "4294967297",
    "8589934592",
    "9999999999",
    "42949672950",
    "0xffffffff",
    "0x100000000",
    "0x123456789",
    "0xFFFFFFFFFF",
    "037777777777",
    "040000000000",
    "077777777777",
    "0X7f.0x0.0X0.0x1",
    "0x7F.1",
    "0177.0.0.01",
    "08",
    "0128",
    "1.08",
    "1.2.3.4 junk",
    "1.2.3.4junk",
    "1.2.3.4\tjunk",
    "1.2.3.4\r\n",
    " 1.2.3.4",
    "\t1.2.3.4",
    "-1",
    "+1",
    "1.-2",
    "1..2",
    "1. 2",
    "1 .2",
    "1,2",
    "1.2.3.4:80",
    "1:80",
    "1.2.3.4:",
    "1.2.3.4:0",
    "1.2.3.4:65535",
    "1.2.3.4:65536",
    "1.2.3.4:80 ",
    "1.2.3.4:0x50",
    "1.2.3.4:010",
    "1.2.3.4:80x",
    "1.2.3.4 :80",
    "localhost",
    "00000000000000000000000000000001",
    "0x00000000000000000000000000000001",
    "1.2.3.00000000000000000000000004",
    "000.000.000.000",
    "0xg",
    "0x.1",
    "1.0x",
    "1.2.3.0x",
    "0xabcdef",
    "0xABCDEF",
    "1.2.3.4/24",
    "[1.2.3.4]",
    "  ",
    "\t",
    "\n",
    "%",
    "\xA0",
};
#define EXTRAS (sizeof EXTRA / sizeof EXTRA[0])

static const DWORD ORDERS[] = {0u, 1u, 0x01020304u, 0x80FF7F01u, 0xFFFFFFFFu, 0x0000ABCDu, 0xABCD0000u};
#define ORDER_COUNT (sizeof ORDERS / sizeof ORDERS[0])

static const DWORD ADDRESSES[] = {0u, 0x0100007Fu, 0x04030201u, 0xFFFFFFFFu, 0x64FF0A09u, 0x0AC8630Bu};
#define ADDRESS_COUNT (sizeof ADDRESSES / sizeof ADDRESSES[0])

static const char HEX[] = "0123456789abcdef";
static char row[256];
static DWORD filled;

static void add(char unit) {
    row[filled] = unit;
    filled++;
}

static void add_text(const char *text) {
    while (*text != 0) {
        add(*text);
        text++;
    }
}

static void add_hex(DWORD value, int digits) {
    int shift;
    for (shift = 4 * (digits - 1); shift >= 0; shift -= 4) {
        add(HEX[(value >> shift) & 0xFu]);
    }
}

static void add_dec(DWORD value) {
    char digits[11];
    int at = 10;
    digits[10] = 0;
    do {
        at--;
        digits[at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    add_text(digits + at);
}

static void add_escaped(const char *text) {
    while (*text != 0) {
        unsigned char unit = (unsigned char)*text;
        if (unit == ' ') {
            add('_');
        } else if (unit >= 0x21u && unit <= 0x7Eu && unit != '_' && unit != '%') {
            add((char)unit);
        } else {
            add('%');
            add_hex(unit, 2);
        }
        text++;
    }
}

static void add_error(void) {
    DWORD error = GetLastError();
    if (error != MARK) {
        add('!');
        add_hex(error, 8);
    }
}

static void finish(void) {
    add('\r');
    add('\n');
    add(0);
    put(row);
    filled = 0;
}

static void address(char kind, DWORD index, const char *text) {
    DWORD got;
    add(kind);
    add_dec(index);
    add('=');
    add_escaped(text);
    add(' ');
    SetLastError(MARK);
    got = inet_addr(text);
    add_hex(got, 8);
    add_error();
    finish();
}

static void grid(void) {
    char text[LONGEST + 1];
    DWORD index = 0;
    DWORD len;
    for (len = 0; len <= LONGEST; len++) {
        DWORD count = 1;
        DWORD n;
        DWORD i;
        for (i = 0; i < len; i++) {
            count *= SYMBOLS;
        }
        for (n = 0; n < count; n++) {
            DWORD rest = n;
            for (i = len; i > 0; i--) {
                text[i - 1] = ALPHABET[rest % SYMBOLS];
                rest /= SYMBOLS;
            }
            text[len] = 0;
            address('g', index, text);
            index++;
        }
    }
}

static void spaces(const char *label, int before) {
    char text[16];
    DWORD unit;
    add_text(label);
    add('=');
    for (unit = 1; unit <= 0xFFu; unit++) {
        const char *from = "1.2.3.4";
        DWORD at = 0;
        if (before) {
            text[at] = (char)unit;
            at++;
        }
        while (*from != 0) {
            text[at] = *from;
            at++;
            from++;
        }
        if (!before) {
            text[at] = (char)unit;
            at++;
            text[at] = 'z';
            at++;
        }
        text[at] = 0;
        if (inet_addr(text) == 0x04030201u) {
            add_hex(unit, 2);
            add(' ');
        }
    }
    finish();
}

static void orders(const char *when) {
    DWORD i;
    for (i = 0; i < ORDER_COUNT; i++) {
        DWORD value = ORDERS[i];
        add_text("order.");
        add_text(when);
        add('.');
        add_hex(value, 8);
        add('=');
        SetLastError(MARK);
        add_hex(htonl(value), 8);
        add(' ');
        add_hex(ntohl(value), 8);
        add(' ');
        add_hex(htons(value) & 0xFFFFu, 4);
        add(' ');
        add_hex(ntohs(value) & 0xFFFFu, 4);
        add_error();
        finish();
    }
}

static void texts(const char *when) {
    DWORD i;
    for (i = 0; i < ADDRESS_COUNT; i++) {
        char *text;
        add_text("ntoa.");
        add_text(when);
        add('.');
        add_hex(ADDRESSES[i], 8);
        add('=');
        SetLastError(MARK);
        text = inet_ntoa(ADDRESSES[i]);
        if (text == NULL) {
            add_text("NULL");
        } else {
            add_escaped(text);
        }
        add_error();
        finish();
    }
}

typedef struct {
    DWORD ordinal;
    const char *name;
} EXPORTED;

static const EXPORTED ORDINALS[] = {
    {8, "htonl"},
    {9, "htons"},
    {11, "inet_addr"},
    {12, "inet_ntoa"},
    {14, "ntohl"},
    {15, "ntohs"},
    {111, "WSAGetLastError"},
    {112, "WSASetLastError"},
    {115, "WSAStartup"},
    {116, "WSACleanup"},
};

static void ordinals(void) {
    HANDLE module = GetModuleHandleA("ws2_32.dll");
    DWORD i;
    for (i = 0; i < sizeof(ORDINALS) / sizeof(ORDINALS[0]); i++) {
        put("ordinal.");
        line(ORDINALS[i].name, GetProcAddress(module, (LPCSTR)(__UINTPTR_TYPE__)ORDINALS[i].ordinal) == GetProcAddress(module, ORDINALS[i].name));
    }
}

static char *other_text;

static DWORD WINAPI other(LPVOID parameter) {
    (void)parameter;
    other_text = inet_ntoa(0x08080808u);
    return 0;
}

static void places(void) {
    char *first = inet_ntoa(0x01010101u);
    char *second = inet_ntoa(0x02020202u);
    HANDLE thread;
    DWORD id;
    line("ntoa.same_place", first == second);
    put("ntoa.first_now=");
    put(first);
    put("\r\n");
    thread = CreateThread(NULL, 0, other, NULL, 0, &id);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    line("ntoa.other_thread_same_place", other_text == first);
    put("ntoa.after_other=");
    put(first);
    put("\r\n");
}

void entry(void) {
    static WSADATA data;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("netaddr: start\r\n");
    ordinals();
    orders("before");
    texts("before");
    address('b', 0, "1.2.3.4");
    SetLastError(MARK);
    address('b', 1, "x");
    add_text("null=");
    SetLastError(MARK);
    add_hex(inet_addr(NULL), 8);
    add_error();
    finish();
    line("startup", (DWORD)WSAStartup(0x0202, &data));
    orders("started");
    texts("started");
    places();
    grid();
    for (i = 0; i < EXTRAS; i++) {
        address('e', i, EXTRA[i]);
    }
    spaces("space.after", 0);
    spaces("space.before", 1);
    WSASetLastError(10035);
    line("set.get", GetLastError());
    line("set.wsa", (DWORD)WSAGetLastError());
    WSASetLastError(-1);
    line("set.minus", GetLastError());
    line("cleanup", (DWORD)WSACleanup());
    texts("cleaned");
    put("netaddr: end\r\n");
    ExitProcess(42);
}
