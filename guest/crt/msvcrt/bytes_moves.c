#include "internal.h"

/* ---- バイトの写しと回転 (_memccpy・_swab・_strset・_rotl) ----------------------------------- */

/* c を写すところまで (多くても count バイト) を写す。c を写せば次の番地、そうでなければ NULL。 */
void *_memccpy(void *to, const void *from, int c, size_t count) {
    unsigned char *out = (unsigned char *)to;
    const unsigned char *in = (const unsigned char *)from;
    while (count-- != 0) {
        if ((*out++ = *in++) == (unsigned char)c) {
            return out;
        }
    }
    return NULL;
}

/* 隣り合う二バイトを入れ替えて count バイト写す (奇数の最後の一バイトは写さない)。負の count は引数の誤り。 */
void _swab(char *from, char *to, int count) {
    if (count < 0) {
        invalid_parameter();
        return;
    }
    for (; count > 1; count -= 2) {
        char first = from[0];
        to[0] = from[1];
        to[1] = first;
        from += 2;
        to += 2;
    }
}

char *_strnset(char *text, int c, size_t count) {
    char *at = text;
    while (count-- != 0 && *at != 0) {
        *at++ = (char)c;
    }
    return text;
}

char *_strset(char *text, int c) {
    return _strnset(text, c, (size_t)-1);
}

/* _rotl などは clang の組み込みの名前なので、別の名前で定義して記号の名前を付ける (32 ビットは `_` が前に付く)。 */
#ifdef _WIN64
#define SYMBOL(name) __asm__(name)
#else
#define SYMBOL(name) __asm__("_" name)
#endif

unsigned int rotated_left(unsigned int value, int shift) SYMBOL("_rotl");
unsigned int rotated_left(unsigned int value, int shift) {
    shift &= 31;
    return shift == 0 ? value : (value << shift) | (value >> (32 - shift));
}

unsigned int rotated_right(unsigned int value, int shift) SYMBOL("_rotr");
unsigned int rotated_right(unsigned int value, int shift) {
    return rotated_left(value, -shift);
}

unsigned long long_rotated_left(unsigned long value, int shift) SYMBOL("_lrotl");
unsigned long long_rotated_left(unsigned long value, int shift) {
    return rotated_left((unsigned int)value, shift);
}

unsigned long long_rotated_right(unsigned long value, int shift) SYMBOL("_lrotr");
unsigned long long_rotated_right(unsigned long value, int shift) {
    return rotated_right((unsigned int)value, shift);
}
