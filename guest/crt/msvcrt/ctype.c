#include "internal.h"

/* ---- 文字の種類 ("C" のロケール) ---------------------------------------------------------- */

int tolower(int c) {
    return c >= 'A' && c <= 'Z' ? c + ('a' - 'A') : c;
}

int toupper(int c) {
    return c >= 'a' && c <= 'z' ? c - ('a' - 'A') : c;
}

int _tolower(int c) {
    return c + ('a' - 'A');
}

int _toupper(int c) {
    return c - ('a' - 'A');
}

int __isascii(int c) {
    return (unsigned int)c < 0x80u;
}

/* 文字の種類のビット (msvcrt の _UPPER など。GetStringTypeW の CT_CTYPE1 と同じ)。 */
#define UPPER 0x001
#define LOWER 0x002
#define DIGIT 0x004
#define SPACE 0x008
#define PUNCT 0x010
#define CONTROL 0x020
#define BLANK 0x040
#define HEX 0x080
#define ALPHA 0x100

/* 同じ種類が続く欄。 */
#define X2(kind) kind, kind
#define X4(kind) X2(kind), X2(kind)
#define X6(kind) X4(kind), X2(kind)
#define X8(kind) X4(kind), X4(kind)
#define X16(kind) X8(kind), X8(kind)

/* 0 から 0x7F の種類。letter は英字だけに、tab は 0x09 だけに足すビット。 */
#define ASCII_KINDS(letter, tab)                                                                                      \
    /* 0x00 */ X8(CONTROL), CONTROL, CONTROL | SPACE | (tab), X4(CONTROL | SPACE), X2(CONTROL),                       \
    /* 0x10 */ X16(CONTROL),                                                                                          \
    /* 0x20 */ BLANK | SPACE, X8(PUNCT), X6(PUNCT), PUNCT,                                                            \
    /* 0x30 */ X8(DIGIT | HEX), X2(DIGIT | HEX), X6(PUNCT),                                                           \
    /* 0x40 */ PUNCT, X6(UPPER | HEX | (letter)), UPPER | (letter), X8(UPPER | (letter)),                             \
    /* 0x50 */ X8(UPPER | (letter)), X2(UPPER | (letter)), UPPER | (letter), PUNCT, X4(PUNCT),                        \
    /* 0x60 */ PUNCT, X6(LOWER | HEX | (letter)), LOWER | (letter), X8(LOWER | (letter)),                             \
    /* 0x70 */ X8(LOWER | (letter)), X2(LOWER | (letter)), LOWER | (letter), X4(PUNCT), CONTROL

/* msvcrt は、符号つきの char のまま渡された -128 から -2 と EOF (-1) にも答えるよう、番号 0 の前に 128 欄を置く。 */
#define BELOW 128

/* 0x80 からの 128 欄は 0。 */
static const unsigned short byte_kinds[BELOW + 256] = {
    X16(0), X16(0), X16(0), X16(0), X16(0), X16(0), X16(0), X16(0), ASCII_KINDS(0, 0)};

/* 番号 0 の種類を指す (呼ぶ側は -1 から 255 で引く)。 */
const unsigned short *__pctype_func(void) {
    return byte_kinds + BELOW;
}

int _isctype(int c, int mask) {
    if ((unsigned int)c + BELOW >= BELOW + 256u) {
        CrtUnsupported("_isctype", "文字の種類の表の外の値");
    }
    return byte_kinds[BELOW + c] & mask;
}

int _isctype_l(int c, int mask, const void *locale) {
    c_locale_only("_isctype_l", locale);
    return _isctype(c, mask);
}

int isalnum(int c) {
    return _isctype(c, UPPER | LOWER | DIGIT | ALPHA);
}

int isalpha(int c) {
    return _isctype(c, UPPER | LOWER | ALPHA);
}

int iscntrl(int c) {
    return _isctype(c, CONTROL);
}

int isdigit(int c) {
    return _isctype(c, DIGIT);
}

int isgraph(int c) {
    return _isctype(c, UPPER | LOWER | DIGIT | PUNCT | ALPHA);
}

int islower(int c) {
    return _isctype(c, LOWER);
}

int isprint(int c) {
    return _isctype(c, UPPER | LOWER | DIGIT | PUNCT | BLANK | ALPHA);
}

int ispunct(int c) {
    return _isctype(c, PUNCT);
}

int isspace(int c) {
    return _isctype(c, SPACE);
}

int isupper(int c) {
    return _isctype(c, UPPER);
}

int isxdigit(int c) {
    return _isctype(c, HEX);
}

/* ---- 16 ビットの単位の種類 ------------------------------------------------------------------ */

#define CT_CTYPE1 1u

IMPORT BOOL WINAPI GetStringTypeW(DWORD kind, const WCHAR *text, int count, WCHAR *types);

/* msvcrt が自分で持つ 0 から 0xFF の種類。GetStringTypeW の答えと、0x85・0xAA・0xAD・0xB5・0xBA が違う。 */
static const WCHAR unit_kinds[] = {
    ASCII_KINDS(ALPHA, BLANK),
    /* 0x80 */ X16(CONTROL),
    /* 0x90 */ X16(CONTROL),
    /* 0xA0 */ BLANK | SPACE, X8(PUNCT), X6(PUNCT), PUNCT,
    /* 0xB0 */ X2(PUNCT), X2(PUNCT | DIGIT), X4(PUNCT), PUNCT, PUNCT | DIGIT, X6(PUNCT),
    /* 0xC0 */ X16(ALPHA | UPPER),
    /* 0xD0 */ X6(ALPHA | UPPER), ALPHA | UPPER, PUNCT, X6(ALPHA | UPPER), ALPHA | UPPER, ALPHA | LOWER,
    /* 0xE0 */ X16(ALPHA | LOWER),
    /* 0xF0 */ X6(ALPHA | LOWER), ALPHA | LOWER, PUNCT, X8(ALPHA | LOWER)};
_Static_assert(sizeof(unit_kinds) == 256 * sizeof(WCHAR), "0 から 0xFF の欄");

/* 0x100 からは OS の表。WEOF (0xFFFF) は何の種類でもない。 */
int iswctype(WCHAR unit, WCHAR mask) {
    WCHAR kinds = 0;
    if (unit < 0x100) {
        return unit_kinds[unit] & mask;
    }
    if (unit == 0xFFFF || !GetStringTypeW(CT_CTYPE1, &unit, 1, &kinds)) {
        return 0;
    }
    return kinds & mask;
}

int iswalpha(WCHAR unit) {
    return iswctype(unit, UPPER | LOWER | ALPHA);
}

int iswdigit(WCHAR unit) {
    return iswctype(unit, DIGIT);
}

int iswspace(WCHAR unit) {
    return iswctype(unit, SPACE);
}

/* "C" のロケールでは ASCII の英字だけを写す。 */
WCHAR towlower(WCHAR unit) {
    return (WCHAR)tolower(unit);
}

WCHAR towupper(WCHAR unit) {
    return (WCHAR)toupper(unit);
}

int _iswctype_l(WCHAR unit, WCHAR mask, const void *locale) {
    c_locale_only("_iswctype_l", locale);
    return iswctype(unit, mask);
}

WCHAR _towlower_l(WCHAR unit, const void *locale) {
    c_locale_only("_towlower_l", locale);
    return towlower(unit);
}

WCHAR _towupper_l(WCHAR unit, const void *locale) {
    c_locale_only("_towupper_l", locale);
    return towupper(unit);
}
