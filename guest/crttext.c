/*
 * msvcrt.dll のバイトの文字列の関数。書き方は guest/textgrid.h と同じ。加えて次を書く。
 *
 * - is.<関数>・isctype: 文字の種類の関数の -128 から 255 の答え。続く同じ値はまとめて `<初め>:<値>` と書く。pctype: __pctype_func の表。
 * - rev.*: _strrev。memi.*: _memicmp と _memicmp_l(ロケールは NULL)。ncnt.*: __strncnt。cmpi: _strcmpi。
 * - ascii・plain: __isascii と、確かめずに写す _tolower・_toupper。
 */
#include "row.h"
#include "crt.h"

IMPORT size_t strspn(const char *text, const char *set);
IMPORT size_t strcspn(const char *text, const char *set);
IMPORT char *strpbrk(const char *text, const char *set);
IMPORT char *strncat(char *to, const char *from, size_t n);
IMPORT int _strnicmp(const char *a, const char *b, size_t n);
IMPORT int _strcmpi(const char *a, const char *b);
IMPORT char *_strlwr(char *text);
IMPORT char *_strupr(char *text);
IMPORT char *_strrev(char *text);
IMPORT size_t strnlen(const char *text, size_t n);
IMPORT size_t __strncnt(const char *text, size_t n);
IMPORT int _memicmp(const void *a, const void *b, size_t n);
IMPORT int _memicmp_l(const void *a, const void *b, size_t n, void *locale);
IMPORT int isalnum(int c);
IMPORT int isalpha(int c);
IMPORT int iscntrl(int c);
IMPORT int isdigit(int c);
IMPORT int isgraph(int c);
IMPORT int islower(int c);
IMPORT int isprint(int c);
IMPORT int ispunct(int c);
IMPORT int isupper(int c);
IMPORT int _isctype(int c, int mask);
IMPORT const unsigned short *__pctype_func(void);
IMPORT int __isascii(int c);
IMPORT int _tolower(int c);
IMPORT int _toupper(int c);

#define UNIT char
#define HIGH ((char)0xE0)
#define SPN strspn
#define CSPN strcspn
#define PBRK strpbrk
#define STR strstr
#define CHR strchr
#define RCHR strrchr
#define CMP strcmp
#define ICMP _stricmp
#define NCMP strncmp
#define NICMP _strnicmp
#define CAT strcat
#define CPY strcpy
#define NCAT strncat
#define NCPY strncpy
#define NLEN strnlen
#define TOK strtok
#define LWR _strlwr
#define UPR _strupr
#define DUP _strdup
#include "textgrid.h"

static int whole(int c) { return _isctype(c, 0xFFFF); }
static int table(int c) { return __pctype_func()[c]; }

typedef struct Kind {
    const char *label;
    int (*ask)(int);
    int first;
} Kind;

static const Kind KINDS[17] = {
    {"is.alnum", isalnum, -128}, {"is.alpha", isalpha, -128}, {"is.cntrl", iscntrl, -128}, {"is.digit", isdigit, -128}, {"is.graph", isgraph, -128},
    {"is.lower", islower, -128}, {"is.print", isprint, -128}, {"is.punct", ispunct, -128}, {"is.space", isspace, -128}, {"is.upper", isupper, -128},
    {"is.xdigit", isxdigit, -128}, {"isctype", whole, -128}, {"pctype", table, -128}, {"ascii", __isascii, -128},
    {"plain.lower", _tolower, 0x41}, {"plain.upper", _toupper, 0x61}, {"lower", tolower, -128},
};

static void kinds(void) {
    DWORD at;
    for (at = 0; at < 17; at++) {
        int c, before = 0;
        add_text(KINDS[at].label);
        add('=');
        for (c = KINDS[at].first; c < 256; c++) {
            int value = KINDS[at].ask(c);
            int shown = at >= 14 ? value - c : value;
            if (c == KINDS[at].first || shown != before) {
                add_value(c);
                add(':');
                add_value(shown);
                before = shown;
            }
        }
        finish();
    }
}

static void bytes(void) {
    static const char letters[4] = {'a', 'A', 0, HIGH};
    char a[2], b[2], text[8];
    DWORD left, right, n;
    for (left = 0; left < 16; left++) {
        for (right = 0; right < 16; right++) {
            a[0] = letters[left / 4];
            a[1] = letters[left % 4];
            b[0] = letters[right / 4];
            b[1] = letters[right % 4];
            add_text("memi.");
            add_number(left);
            add_number(right);
            add('=');
            for (n = 0; n < 3; n++) {
                add_value(_memicmp(a, b, n));
                add_value(_memicmp_l(a, b, n, NULL));
            }
            finish();
        }
    }
    for (left = 0; left < 5; left++) {
        for (n = 0; n < 5; n++) {
            text[n] = n < left ? (char)('a' + n) : 0;
        }
        add_text("rev.");
        add_number(left);
        add('=');
        add_text(_strrev(text));
        add_text(" ncnt=");
        for (n = 0; n < 7; n++) {
            add_number(__strncnt(text, n));
        }
        finish();
    }
    add_text("cmpi=");
    add_value(_strcmpi("aB", "Ab"));
    add_value(_strcmpi("a", "B"));
    add_value(_strcmpi("[", "a"));
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crttext: start\r\n");
    text_grid();
    kinds();
    bytes();
    put("crttext: end\r\n");
    ExitProcess(42);
}
