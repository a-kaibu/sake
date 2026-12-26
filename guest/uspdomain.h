/* 測る文字の範囲: U+0000 から U+00FF と、U+2010 から U+2027 の区切りの記号と、コードページ 932 の二バイトの文字 (外字を除く)・半角の仮名。 */
#ifndef SAKE_GUEST_USPDOMAIN_H
#define SAKE_GUEST_USPDOMAIN_H

#include "uspdecl.h"

IMPORT int WINAPI MultiByteToWideChar(UINT page, DWORD flags, const char *bytes, int len, WCHAR *wide, int room);

static BYTE inside[0x10000];
static inline void mark_domain(void) {
    DWORD lead, trail;
    char bytes[2];
    WCHAR wide;
    for (lead = 0; lead < 256; lead++) {
        inside[lead] = 1;
    }
    for (lead = 0xFF61; lead <= 0xFF9F; lead++) {
        inside[lead] = 1;
    }
    for (lead = 0x2010; lead <= 0x2027; lead++) {
        inside[lead] = 1;
    }
    for (lead = 0x81; lead <= 0xFC; lead++) {
        if ((lead > 0x9F && lead < 0xE0) || (lead > 0xEF && lead < 0xFA)) {
            continue;
        }
        for (trail = 0x40; trail <= 0xFC; trail++) {
            bytes[0] = (char)lead;
            bytes[1] = (char)trail;
            if (MultiByteToWideChar(932, 8, bytes, 2, &wide, 1) == 1) {
                inside[wide] = 1;
            }
        }
    }
}

#endif
