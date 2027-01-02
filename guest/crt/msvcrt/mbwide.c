#include "internal.h"

/* ---- 二バイトの文字の種類と変換 (_ismbc*・_mbc*) --------------------------------------------------- */

IMPORT BOOL WINAPI GetStringTypeW(DWORD kind, const WCHAR *text, int count, WCHAR *types);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *from, int length, WCHAR *to, int room);

/* GetStringTypeW の CT_CTYPE1 のビット。 */
#define C1_UPPER 0x001
#define C1_LOWER 0x002
#define C1_DIGIT 0x004
#define C1_SPACE 0x008
#define C1_PUNCT 0x010
#define C1_BLANK 0x040
#define C1_ALPHA 0x100
#define C1_DEFINED 0x200

/* 先行バイトと二バイト目の組か。 */
static int paired(unsigned int c) {
    return c <= 0xFFFF && _ismbblead(c >> 8) && _ismbbtrail(c);
}

/* 文字 c (一バイトか二バイト) を元のコードページで 16 ビットの単位にする。文字でなければ 0。 */
static int unit_of(unsigned int c, WCHAR *unit) {
    char bytes[2];
    int length = c > 0xFF ? 2 : 1;
    bytes[0] = (char)(length == 2 ? c >> 8 : c);
    bytes[1] = (char)c;
    if (mb_page == 0 || (length == 2 && !paired(c))) {
        return 0;
    }
    return MultiByteToWideChar((DWORD)mb_page, 8 /* MB_ERR_INVALID_CHARS */, bytes, length, unit, 1) == 1;
}

static unsigned int kinds_of(unsigned int c) {
    WCHAR unit;
    WCHAR kinds;
    return unit_of(c, &unit) && GetStringTypeW(1 /* CT_CTYPE1 */, &unit, 1, &kinds) ? kinds : 0;
}

#define MBC_KIND(name, mask, single)                    \
    int name(unsigned int c) {                          \
        if (c > 0xFF) {                                 \
            return (kinds_of(c) & (mask)) != 0;         \
        }                                               \
        return single(c);                               \
    }

/* 一バイトの大文字と小文字は、コードページの字の種類 (明示の _MB_CP_SBCS では ASCII だけ)。 */
static int single_upper(unsigned int c) {
    return mb_page == 0 ? c >= 'A' && c <= 'Z' : (kinds_of(c) & C1_UPPER) != 0;
}

static int single_lower(unsigned int c) {
    return mb_page == 0 ? c >= 'a' && c <= 'z' : (kinds_of(c) & C1_LOWER) != 0;
}

/* isdigit と isspace は、種類のビット (_DIGIT・_SPACE) を返す。 */
static int single_digit(unsigned int c) {
    return c >= '0' && c <= '9' ? C1_DIGIT : 0;
}

static int single_space(unsigned int c) {
    return (c >= 9 && c <= 13) || c == ' ' ? C1_SPACE : 0;
}

MBC_KIND(_ismbcalpha, C1_ALPHA, _ismbbalpha)
MBC_KIND(_ismbcupper, C1_UPPER, single_upper)
MBC_KIND(_ismbclower, C1_LOWER, single_lower)
MBC_KIND(_ismbcdigit, C1_DIGIT, single_digit)
MBC_KIND(_ismbcspace, C1_SPACE, single_space)
MBC_KIND(_ismbcalnum, C1_ALPHA | C1_DIGIT, _ismbbalnum)
MBC_KIND(_ismbcpunct, C1_PUNCT, _ismbbpunct)
MBC_KIND(_ismbcgraph, C1_ALPHA | C1_DIGIT | C1_PUNCT, _ismbbgraph)
MBC_KIND(_ismbcprint, C1_DEFINED, _ismbbprint)

/* kind の字を、大文字小文字を変えた字にする。そのページに無ければそのまま。 */
static unsigned int recased(unsigned int c, unsigned int kind, DWORD way) {
    WCHAR unit;
    WCHAR changed;
    char bytes[2];
    BOOL used = 0;
    int length;
    if ((kinds_of(c) & kind) == 0 || !unit_of(c, &unit) || LCMapStringW(0x400, way, &unit, 1, &changed, 1) != 1) {
        return c;
    }
    length = WideCharToMultiByte((unsigned int)mb_page, 0x400 /* WC_NO_BEST_FIT_CHARS */, &changed, 1, bytes, 2, NULL, &used);
    if (used || length != (c > 0xFF ? 2 : 1)) {
        return c;
    }
    return length == 2 ? (unsigned int)(unsigned char)bytes[0] << 8 | (unsigned char)bytes[1] : (unsigned char)bytes[0];
}

unsigned int _mbctolower(unsigned int c) {
    if (mb_page == 0) {
        return c >= 'A' && c <= 'Z' ? c + ('a' - 'A') : c;
    }
    return recased(c, C1_UPPER, 0x100 /* LCMAP_LOWERCASE */);
}

unsigned int _mbctoupper(unsigned int c) {
    if (mb_page == 0) {
        return c >= 'a' && c <= 'z' ? c - ('a' - 'A') : c;
    }
    return recased(c, C1_LOWER, 0x200 /* LCMAP_UPPERCASE */);
}

static int within(unsigned int c, unsigned int first, unsigned int last) {
    return japanese() && c >= first && c <= last;
}

int _ismbchira(unsigned int c) {
    return within(c, 0x829F, 0x82F1);
}

int _ismbckata(unsigned int c) {
    return within(c, 0x8340, 0x8396) && c != 0x837F;
}

int _ismbcsymbol(unsigned int c) {
    return within(c, 0x8141, 0x81AC) && c != 0x817F;
}

int _ismbclegal(unsigned int c) {
    return paired(c);
}

/* JIS の非漢字・第一水準・第二水準。 */
int _ismbcl0(unsigned int c) {
    return within(c, 0x8140, 0x889E) && paired(c);
}

int _ismbcl1(unsigned int c) {
    return within(c, 0x889F, 0x9872) && paired(c);
}

int _ismbcl2(unsigned int c) {
    return within(c, 0x989F, 0xEAA4) && paired(c);
}

unsigned int _mbctohira(unsigned int c) {
    if (!_ismbckata(c) || c > 0x8393) {
        return c;
    }
    return c <= 0x837E ? c - 0x8340 + 0x829F : c - 0x8380 + 0x82DE;
}

unsigned int _mbctokata(unsigned int c) {
    if (!_ismbchira(c)) {
        return c;
    }
    return c <= 0x82DD ? c - 0x829F + 0x8340 : c - 0x82DE + 0x8380;
}

/* JIS の区点 (0x2121 から 0x7E7E) をシフト JIS に。932 でなければそのまま。 */
unsigned int _mbcjistojms(unsigned int c) {
    unsigned int row = c >> 8;
    unsigned int cell = c & 0xFF;
    unsigned int first;
    unsigned int second;
    if (!japanese()) {
        return c;
    }
    if (row < 0x21 || row > 0x7E || cell < 0x21 || cell > 0x7E) {
        return 0;
    }
    first = (row + 1) / 2 + (row <= 0x5E ? 0x70 : 0xB0);
    second = (row & 1) != 0 ? cell + (cell <= 0x5F ? 0x1F : 0x20) : cell + 0x7E;
    return first << 8 | second;
}

unsigned int _mbcjmstojis(unsigned int c) {
    unsigned int first = c >> 8;
    unsigned int second = c & 0xFF;
    unsigned int row;
    unsigned int cell;
    if (!japanese()) {
        return c;
    }
    if (!((first >= 0x81 && first <= 0x9F) || (first >= 0xE0 && first <= 0xEF)) || !_ismbbtrail(second)) {
        return 0;
    }
    row = (first <= 0x9F ? first - 0x70 : first - 0xB0) * 2;
    if (second < 0x9F) {
        row -= 1;
        cell = second - (second > 0x7F ? 0x20 : 0x1F);
    } else {
        cell = second - 0x7E;
    }
    return row << 8 | cell;
}
