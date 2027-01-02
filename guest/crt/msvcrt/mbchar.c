#include "internal.h"

/* ---- 多バイトの文字の種類と変換 (_ismbb*・_ismbc*・_mbc*・_mbbtype・_mbsbtype) ---------------------------
 * バイトの種類はコードページ (mbctype.c の _setmbcp) で決まる。カタカナと記号のバイトは 932 だけにある。二バイトの
 * 文字の種類は、その文字を 16 ビットの単位にして GetStringTypeW に尋ねる。 */

typedef unsigned char mbchar;

static int japanese(void) {
    return _getmbcp() == 932;
}

/* 半角カタカナ (_MS) と、その区切りと長音などの記号 (_MP)。 */
#define MS 1
#define MP 2

static int kana_kind(unsigned int c) {
    c &= 0xFFu;
    if (!japanese()) {
        return 0;
    }
    if (c >= 0xA6 && c <= 0xDF) {
        return MS;
    }
    return c >= 0xA1 && c <= 0xA5 ? MP : 0;
}

/* _ismbb* は下位 8 ビットを見て、0 か 1 を返す。 */
int _ismbbkana(unsigned int c) {
    return kana_kind(c) != 0;
}

int _ismbbkalnum(unsigned int c) {
    return (kana_kind(c) & MS) != 0;
}

int _ismbbkpunct(unsigned int c) {
    return (kana_kind(c) & MP) != 0;
}

int _ismbbkprint(unsigned int c) {
    return kana_kind(c) != 0;
}

static int ascii_alpha(unsigned int c) {
    return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z');
}

static int ascii_digit(unsigned int c) {
    return c >= '0' && c <= '9';
}

int _ismbbalpha(unsigned int c) {
    return ascii_alpha(c & 0xFFu) || (kana_kind(c) & MS) != 0;
}

int _ismbbalnum(unsigned int c) {
    return _ismbbalpha(c) || ascii_digit(c & 0xFFu);
}

int _ismbbpunct(unsigned int c) {
    unsigned int byte = c & 0xFFu;
    return (byte > ' ' && byte < 0x7F && !ascii_alpha(byte) && !ascii_digit(byte)) || (kana_kind(c) & MP) != 0;
}

int _ismbbgraph(unsigned int c) {
    unsigned int byte = c & 0xFFu;
    return (byte > ' ' && byte < 0x7F) || kana_kind(c) != 0;
}

int _ismbbprint(unsigned int c) {
    unsigned int byte = c & 0xFFu;
    return (byte >= ' ' && byte < 0x7F) || kana_kind(c) != 0;
}

/* 二バイト目に使えるバイト。 */
int _ismbbtrail(unsigned int c) {
    c &= 0xFFu;
    switch (_getmbcp()) {
    case 932:
        return c >= 0x40 && c <= 0xFC && c != 0x7F;
    default:
        return 0;
    }
}

/* ---- バイトの位置の種類 ---- */

#define MBC_ILLEGAL (-1)
#define MBC_SINGLE 0
#define MBC_LEAD 1
#define MBC_TRAIL 2

/* 前の種類が type のときの、バイト c の種類。 */
int _mbbtype(mbchar c, int type) {
    if (type == MBC_LEAD) {
        return _ismbbtrail(c) ? MBC_TRAIL : MBC_ILLEGAL;
    }
    if (_ismbblead(c)) {
        return MBC_LEAD;
    }
    return _ismbbprint(c) ? MBC_SINGLE : MBC_ILLEGAL;
}

/* 文字列の at バイト目の種類。 */
int _mbsbtype(const mbchar *s, size_t at) {
    int type = MBC_SINGLE;
    size_t i;
    if (s == NULL) {
        invalid_parameter();
        return MBC_ILLEGAL;
    }
    /* 一バイトだけのコードページでは、終わりの 0 の位置も一バイトの字。 */
    if (_getmbcp() == 0) {
        return MBC_SINGLE;
    }
    for (i = 0; i <= at; i++) {
        if (s[i] == 0) {
            return MBC_ILLEGAL;
        }
        type = _mbbtype(s[i], type);
    }
    return type;
}

/* at が start からの文字の二バイト目 (trail) か先頭 (lead) か。当たれば -1。 */
static int second_of(const mbchar *start, const mbchar *at) {
    int second = 0;
    for (; start < at; start++) {
        second = !second && _ismbblead(*start);
    }
    return second;
}

int _ismbslead(const mbchar *start, const mbchar *at) {
    if (start == NULL || at == NULL) {
        invalid_parameter();
        return 0;
    }
    return start <= at && !second_of(start, at) && _ismbblead(*at) ? -1 : 0;
}

int _ismbstrail(const mbchar *start, const mbchar *at) {
    if (start == NULL || at == NULL) {
        invalid_parameter();
        return 0;
    }
    return start <= at && second_of(start, at) ? -1 : 0;
}
