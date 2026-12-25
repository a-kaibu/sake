/*
 * 文字列から書式で読む縦断シナリオ (msvcrt.dll の sscanf): 整数・浮動小数点数・文字列・文字の組・字数。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使う翻訳単位の印 (CRT を結ばないので自分で置く)。 */
int _fltused = 0;

static const char *const integer_inputs[] = {
    "",      " ",     "0",     "12",     "-12",  "+12",   "  42x",  "x",    "-",     "+",     "- 1",   "077",
    "0x1F",  "0X",    "0x",    "0xg",    "08",   "-0x10", "99999999999", "4294967296", "123456789012345678901", "1,2",
};
static const char *const integer_formats[] = {"%d%n", "%i%n", "%u%n", "%x%n", "%o%n", "%X%n", "%p%n", "%2d%n", "%1i%n", "%3x%n"};

static void integers(void) {
    int i;
    int j;
    for (j = 0; j < (int)(sizeof(integer_formats) / sizeof(*integer_formats)); j++) {
        for (i = 0; i < (int)(sizeof(integer_inputs) / sizeof(*integer_inputs)); i++) {
            int value = 0x5A5A5A5A;
            int used = -5;
            int count = sscanf(integer_inputs[i], integer_formats[j], &value, &used);
            line("format", (DWORD)j);
            line("input", (DWORD)i);
            line("count", (DWORD)count);
            line("value", (DWORD)value);
            line("used", (DWORD)used);
        }
    }
}

static void sizes(void) {
    struct {
        short low;
        short guard;
    } half = {0x1111, 0x2222};
    unsigned long long wide[3] = {0, 0, 0};
    long long_value = 0;
    int count = sscanf("70000 -1234567890123 7fffffffffffffff 99 5", "%hd %lld %I64x %I32d %ld", &half.low, &wide[0], &wide[1],
                       &wide[2], &long_value);
    line("sizes.count", (DWORD)count);
    line("sizes.short", (DWORD)(unsigned short)half.low);
    line("sizes.guard", (DWORD)half.guard);
    line("sizes.ll.low", (DWORD)wide[0]);
    line("sizes.ll.high", (DWORD)(wide[0] >> 32));
    line("sizes.i64.high", (DWORD)(wide[1] >> 32));
    line("sizes.i32", (DWORD)wide[2]);
    line("sizes.long", (DWORD)long_value);
}

static const char *const float_inputs[] = {
    "",      "0",       "1",      "-1.5",   "+.5",     "5.",      ".",       "e5",       "1e5",    "1E-5",
    "1e",    "1e+",     "1ex",    "1.5d3",  "inf",     "nan",     "0x10",    "1e400",    "-1e-400", "3.4028235677973366e38",
    "1.00000005960464477539", "1.000000178813934326171875", "16777217", "4.9406564584124654e-324", "1.4e-45", "0.1",
    "123456789012345678901234567890", "  \t\n 2.5kg",
};

static void floats(void) {
    int i;
    for (i = 0; i < (int)(sizeof(float_inputs) / sizeof(*float_inputs)); i++) {
        union {
            float f;
            unsigned int bits;
        } single;
        union {
            double d;
            unsigned long long bits;
        } twice;
        int used = -5;
        int narrow_used = -5;
        int count;
        single.bits = 0x5A5A5A5Au;
        twice.bits = 0x5A5A5A5A5A5A5A5Aull;
        count = sscanf(float_inputs[i], "%lf%n", &twice.d, &used);
        line("float.input", (DWORD)i);
        line("double.count", (DWORD)count);
        line("double.low", (DWORD)twice.bits);
        line("double.high", (DWORD)(twice.bits >> 32));
        line("double.used", (DWORD)used);
        count = sscanf(float_inputs[i], "%g%n", &single.f, &narrow_used);
        line("single.count", (DWORD)count);
        line("single.bits", single.bits);
        line("single.used", (DWORD)narrow_used);
    }
    {
        float f = 0;
        int rest = 0;
        line("width.count", (DWORD)sscanf("12.75", "%4f%d", &f, &rest));
        line("width.rest", (DWORD)rest);
        line("width.value", (DWORD)(int)(f * 100));
    }
}

static void hex(unsigned char byte) {
    char text[3];
    text[0] = "0123456789abcdef"[byte >> 4];
    text[1] = "0123456789abcdef"[byte & 15];
    text[2] = 0;
    put(text);
}

static void show(const char *name, int count, const char *text, int size) {
    int i;
    put(name);
    line(".count", (DWORD)count);
    put(name);
    put(".bytes=");
    for (i = 0; i < size; i++) {
        hex((unsigned char)text[i]);
    }
    put("\r\n");
}

#define TEXT(name, input, format)                  \
    do {                                           \
        char text[24];                             \
        memset(text, '#', sizeof(text));           \
        show(name, sscanf(input, format, text), text, 12); \
    } while (0)

static void strings(void) {
    TEXT("s", "  hello world", "%s");
    TEXT("s.width", "hello", "%3s");
    TEXT("s.empty", "   ", "%s");
    TEXT("c", " ab", "%c");
    TEXT("c.width", "abc", "%2c");
    TEXT("c.short", "ab", "%5c");
    TEXT("c.empty", "", "%c");
    TEXT("set", "aabbccd", "%[abc]");
    TEXT("set.not", "key=value", "%[^=]");
    TEXT("set.range", "abcxyz-9", "%[a-c]");
    TEXT("set.reversed", "abcxyz", "%[c-a]");
    TEXT("set.first_bracket", "]]a", "%[]]");
    TEXT("set.first_dash", "-a-b", "%[-a]");
    TEXT("set.last_dash", "a-a-b", "%[a-]");
    TEXT("set.none", "xyz", "%[a]");
    TEXT("set.width", "aaaaa", "%2[a]");
    TEXT("set.space", "  a", "%[ a]");
    TEXT("short.s", "abc", "%hs");
    TEXT("long.s", "ab\xe9 z", "%ls");
    TEXT("big.s", "abc", "%S");
    TEXT("big.c", "abc", "%2C");
    TEXT("long.set", "aab", "%l[a]");
    TEXT("hs.big", "abc", "%hS");
}

static void flows(void) {
    int a = -1;
    int b = -1;
    char word[16] = {0};
    int used = -1;
    line("literal", (DWORD)sscanf("a=1,b=2", "a=%d,b=%d", &a, &b));
    line("literal.a", (DWORD)a);
    line("literal.b", (DWORD)b);
    line("literal.first", (DWORD)sscanf("x", "a%d", &a));
    line("literal.empty", (DWORD)sscanf("", "a"));
    line("literal.after", (DWORD)sscanf("1", "%dabc", &a));
    line("space", (DWORD)sscanf("  7   8", " %d%d", &a, &b));
    line("space.b", (DWORD)b);
    line("percent", (DWORD)sscanf("50% 9", "%d%% %d", &a, &b));
    line("percent.b", (DWORD)b);
    line("suppress.only", (DWORD)sscanf("12", "%*d"));
    line("suppress.then_end", (DWORD)sscanf("12", "%*d%d", &a));
    line("suppress.value", (DWORD)sscanf("12 13", "%*d %d", &a));
    line("suppress.a", (DWORD)a);
    line("end", (DWORD)sscanf("", "%d", &a));
    line("blank", (DWORD)sscanf("   ", "%d", &a));
    line("n.end", (DWORD)sscanf("", "%n", &used));
    line("n.end.used", (DWORD)used);
    line("n.first", (DWORD)sscanf("ab", "%n%s", &used, word));
    line("n.first.used", (DWORD)used);
    line("n.blank", (DWORD)sscanf("5   ", "%d %n", &a, &used));
    line("n.blank.used", (DWORD)used);
    line("empty_format", (DWORD)sscanf("abc", ""));
    line("unknown", (DWORD)sscanf("abc", "%y", &a));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    integers();
    sizes();
    floats();
    strings();
    flows();
    exit(42);
}
