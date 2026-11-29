#include "internal.h"

/* ---- 文字の種類 ("C" のロケール) ---------------------------------------------------------- */

int tolower(int c) {
    return c >= 'A' && c <= 'Z' ? c + ('a' - 'A') : c;
}

int toupper(int c) {
    return c >= 'a' && c <= 'z' ? c - ('a' - 'A') : c;
}

/* msvcrt の文字の種類の表の _SPACE と _HEX のビット。 */
#define SPACE_BIT 0x08
#define HEX_BIT 0x80

int isspace(int c) {
    return (c == ' ' || (c >= '\t' && c <= '\r')) ? SPACE_BIT : 0;
}

int isxdigit(int c) {
    return ((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F')) ? HEX_BIT : 0;
}

int _stricmp(const char *a, const char *b) {
    int x;
    int y;
    do {
        x = tolower((unsigned char)*a++);
        y = tolower((unsigned char)*b++);
    } while (x != 0 && x == y);
    return x == y ? 0 : (x < y ? -1 : 1);
}
