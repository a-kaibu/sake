/*
 * 数と通貨の書式 (GetNumberFormatEx・W・A、GetCurrencyFormatEx・W・A)。
 *
 * 一行は `名前.番号=答え error=最後のエラー (前に 1234) [書かれた文字]`。0x20 から 0x7E はそのまま、他は \xxxx。
 */
#include "out.h"

typedef unsigned short WCHAR16;

typedef struct {
    unsigned int digits;
    unsigned int leading_zero;
    unsigned int grouping;
    const WCHAR16 *decimal;
    const WCHAR16 *thousand;
    unsigned int negative;
} NUMBERFMT16;

typedef struct {
    unsigned int digits;
    unsigned int leading_zero;
    unsigned int grouping;
    const WCHAR16 *decimal;
    const WCHAR16 *thousand;
    unsigned int negative;
    unsigned int positive;
    const WCHAR16 *symbol;
} CURRENCYFMT16;

typedef struct {
    unsigned int digits;
    unsigned int leading_zero;
    unsigned int grouping;
    const char *decimal;
    const char *thousand;
    unsigned int negative;
} NUMBERFMTA8;

IMPORT int WINAPI GetNumberFormatEx(const WCHAR16 *name, DWORD flags, const WCHAR16 *value, const NUMBERFMT16 *format, WCHAR16 *out_, int size);
IMPORT int WINAPI GetCurrencyFormatEx(const WCHAR16 *name, DWORD flags, const WCHAR16 *value, const CURRENCYFMT16 *format, WCHAR16 *out_, int size);
IMPORT int WINAPI GetNumberFormatW(DWORD locale, DWORD flags, const WCHAR16 *value, const NUMBERFMT16 *format, WCHAR16 *out_, int size);
IMPORT int WINAPI GetCurrencyFormatW(DWORD locale, DWORD flags, const WCHAR16 *value, const CURRENCYFMT16 *format, WCHAR16 *out_, int size);
IMPORT int WINAPI GetNumberFormatA(DWORD locale, DWORD flags, const char *value, const NUMBERFMTA8 *format, char *out_, int size);
IMPORT int WINAPI GetCurrencyFormatA(DWORD locale, DWORD flags, const char *value, const void *format, char *out_, int size);

#define MARK 1234u
#define ROOM 128
#define U(text) ((const WCHAR16 *)u"" text)

static WCHAR16 wide[ROOM];
static char narrow[ROOM];

static void clear(void) {
    int i;
    for (i = 0; i < ROOM; i++) {
        wide[i] = 0xCCCC;
        narrow[i] = (char)0xCC;
    }
}

static void head(const char *name, DWORD index, int got, DWORD error) {
    put(name);
    put(".");
    put_hex(index);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
}

static void character(DWORD value) {
    char text[6];
    int i;
    if (value >= 0x20 && value < 0x7F) {
        text[0] = (char)value;
        text[1] = 0;
    } else {
        text[0] = '\\';
        for (i = 0; i < 4; i++) {
            text[1 + i] = "0123456789abcdef"[(value >> (12 - 4 * i)) & 15];
        }
        text[5] = 0;
    }
    put(text);
}

static void finish(const char *name, DWORD index, int got, DWORD error, int ascii) {
    int i, end = ROOM;
    head(name, index, got, error);
    put(" [");
    while (end > 0 && (ascii ? narrow[end - 1] == (char)0xCC : wide[end - 1] == 0xCCCC)) {
        end--;
    }
    for (i = 0; i < end; i++) {
        character(ascii ? (unsigned char)narrow[i] : wide[i]);
    }
    put("]\r\n");
}

static void number(DWORD index, const WCHAR16 *name, DWORD flags, const WCHAR16 *value, const NUMBERFMT16 *format, int size) {
    int got;
    DWORD error;
    clear();
    SetLastError(MARK);
    got = GetNumberFormatEx(name, flags, value, format, size < 0 ? NULL : wide, size < 0 ? 0 : size);
    error = GetLastError();
    finish("number", index, got, error, 0);
}

static void currency(DWORD index, const WCHAR16 *name, DWORD flags, const WCHAR16 *value, const CURRENCYFMT16 *format, int size) {
    int got;
    DWORD error;
    clear();
    SetLastError(MARK);
    got = GetCurrencyFormatEx(name, flags, value, format, size < 0 ? NULL : wide, size < 0 ? 0 : size);
    error = GetLastError();
    finish("currency", index, got, error, 0);
}

static void locales(void) {
    static const WCHAR16 *names[] = {U("en-US"), U("ja-JP"), U("fr-FR"), U("de-DE"), U("es-ES"), U(""), U("zh-CN"), U("ko-KR"), U("en-GB"), U("it-IT"), U("ru-RU"), U("pt-BR")};
    static const WCHAR16 *values[] = {U("1234567.891"), U("-1234567.891"), U("0.5"), U("-0.004")};
    DWORD i, j;
    for (i = 0; i < 12; i++) {
        for (j = 0; j < 4; j++) {
            number(100 * i + j, names[i], 0, values[j], NULL, ROOM);
            currency(100 * i + j, names[i], 0, values[j], NULL, ROOM);
        }
    }
}

static void inputs(void) {
    static const WCHAR16 *values[] = {
        U("0"), U("-0"), U("00012"), U("1."), U(".5"), U("-.5"), U("."), U(""), U("-"), U("+1"), U(" 1"), U("1 "),
        U("1e5"), U("abc"), U("1.2.3"), U("--1"), U("1-"), U("1,000"), U("9.999"), U("-9.999"), U("99999.995"),
        U("123456789012345678901234567890.5"), U("0.000000"), U("-0.000001"), U("000.100"), U("1"), U("12"), U("123"),
        U("1234"), U("-1234"),
    };
    DWORD i;
    for (i = 0; i < 30; i++) {
        number(2000 + i, U("en-US"), 0, values[i], NULL, ROOM);
        currency(2000 + i, U("en-US"), 0, values[i], NULL, ROOM);
    }
}

static void customs(void) {
    NUMBERFMT16 format = {2, 1, 3, U("."), U(","), 1};
    CURRENCYFMT16 money = {2, 1, 3, U("."), U(","), 1, 0, U("$")};
    static const unsigned int groupings[] = {0u, 1u, 3u, 9u, 30u, 32u, 320u, 10u, 100u, 4u, 310u, 31u};
    static const WCHAR16 *values[] = {U("-1234567.891"), U("0.5"), U("1234567.891")};
    DWORD i, j;
    for (i = 0; i < 5; i++) {
        format.negative = i;
        number(3000 + i, U("en-US"), 0, values[0], &format, ROOM);
    }
    format.negative = 5;
    number(3005, U("en-US"), 0, values[0], &format, ROOM);
    format.negative = 1;
    for (i = 0; i < 12; i++) {
        format.grouping = groupings[i];
        number(3100 + i, U("en-US"), 0, values[2], &format, ROOM);
    }
    format.grouping = 3;
    for (i = 0; i < 11; i++) {
        format.digits = i;
        number(3200 + i, U("en-US"), 0, values[2], &format, ROOM);
    }
    format.digits = 2;
    format.leading_zero = 0;
    number(3300, U("en-US"), 0, values[1], &format, ROOM);
    format.digits = 0;
    number(3301, U("en-US"), 0, values[1], &format, ROOM);
    number(3302, U("en-US"), 0, U("0"), &format, ROOM);
    format.digits = 2;
    format.leading_zero = 2;
    number(3303, U("en-US"), 0, values[1], &format, ROOM);
    format.leading_zero = 1;
    format.decimal = U("::");
    format.thousand = U("");
    number(3304, U("en-US"), 0, values[2], &format, ROOM);
    format.decimal = U("");
    number(3305, U("en-US"), 0, values[2], &format, ROOM);
    format.decimal = U("abcd");
    number(3306, U("en-US"), 0, values[2], &format, ROOM);
    format.decimal = U("1");
    number(3307, U("en-US"), 0, values[2], &format, ROOM);
    format.decimal = NULL;
    number(3308, U("en-US"), 0, values[2], &format, ROOM);
    format.decimal = U(".");
    number(3309, U("en-US"), 0x80000000u, values[2], &format, ROOM);
    for (i = 0; i < 16; i++) {
        money.negative = i;
        currency(4000 + i, U("en-US"), 0, values[0], &money, ROOM);
    }
    money.negative = 1;
    for (i = 0; i < 4; i++) {
        money.positive = i;
        currency(4100 + i, U("en-US"), 0, values[2], &money, ROOM);
    }
    money.positive = 4;
    currency(4104, U("en-US"), 0, values[2], &money, ROOM);
    money.positive = 0;
    money.negative = 16;
    currency(4105, U("en-US"), 0, values[0], &money, ROOM);
    money.negative = 1;
    money.symbol = U("");
    currency(4106, U("en-US"), 0, values[0], &money, ROOM);
    money.symbol = U("yen!");
    currency(4107, U("en-US"), 0, values[0], &money, ROOM);
    for (j = 0; j < 2; j++) {
        static const int sizes[] = {-1, 0, 1, 10, 13, 14};
        for (i = 0; i < 6; i++) {
            if (j == 0) {
                number(5000 + i, U("en-US"), 0, U("1234567.891"), NULL, sizes[i]);
            } else {
                currency(5000 + i, U("en-US"), 0, U("1234567.891"), NULL, sizes[i]);
            }
        }
    }
}

static void errors(void) {
    static const DWORD flags[] = {1u, 0x10u, 0x40000000u, 0x80000000u, 0x20000000u};
    NUMBERFMT16 format = {2, 1, 3, U("."), U(","), 1};
    DWORD i;
    for (i = 0; i < 5; i++) {
        number(6000 + i, U("en-US"), flags[i], U("1"), NULL, ROOM);
        currency(6000 + i, U("en-US"), flags[i], U("1"), NULL, ROOM);
    }
    number(6005, U("xx-YY"), 0, U("1"), NULL, ROOM);
    number(6006, NULL, 0, U("1"), NULL, ROOM);
    number(6007, U("!sort"), 0, U("1"), NULL, ROOM);
    format.digits = 10;
    number(6008, U("en-US"), 0, U("1"), &format, ROOM);
}

static void identified(void) {
    static const DWORD ids[] = {0x409u, 0x411u, 0x40cu, 0x7fu, 0x400u, 0x800u, 0x0u, 0x1234u};
    DWORD i, error;
    int got;
    for (i = 0; i < 8; i++) {
        clear();
        SetLastError(MARK);
        got = GetNumberFormatW(ids[i], 0, U("-1234567.891"), NULL, wide, ROOM);
        error = GetLastError();
        finish("numberw", i, got, error, 0);
        clear();
        SetLastError(MARK);
        got = GetCurrencyFormatW(ids[i], 0, U("-1234567.891"), NULL, wide, ROOM);
        error = GetLastError();
        finish("currencyw", i, got, error, 0);
        clear();
        SetLastError(MARK);
        got = GetNumberFormatA(ids[i], 0, "-1234567.891", NULL, narrow, ROOM);
        error = GetLastError();
        finish("numbera", i, got, error, 1);
        clear();
        SetLastError(MARK);
        got = GetCurrencyFormatA(ids[i], 0, "-1234567.891", NULL, narrow, ROOM);
        error = GetLastError();
        finish("currencya", i, got, error, 1);
    }
    clear();
    SetLastError(MARK);
    got = GetNumberFormatA(0x409u, 0, "12", NULL, NULL, 0);
    error = GetLastError();
    finish("numbera", 8, got, error, 1);
    clear();
    SetLastError(MARK);
    got = GetNumberFormatA(0x409u, 0, "1234567", NULL, narrow, 4);
    error = GetLastError();
    finish("numbera", 9, got, error, 1);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("numfmt: start\r\n");
    locales();
    inputs();
    customs();
    errors();
    identified();
    ExitProcess(42);
}
