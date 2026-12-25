/* 音の圧縮の ADPCM のゲストが使う、入れ物と変換と乱数の塊。 */
#ifndef SAKE_GUEST_ACMCODEC_H
#define SAKE_GUEST_ACMCODEC_H

#include "acm.h"

static BYTE source[8192];
static BYTE target[40000];
/* 変換の先の、書かれうる長さ (四つのブロックの標本と、その後の 4 バイト)。 */
static DWORD reach;
static DWORD state = 12345;

static BYTE next(void) {
    state = state * 1103515245u + 12345u;
    return (BYTE)(state >> 16);
}

static void convert(HACMSTREAM stream, const char *name, DWORD in, DWORD room, DWORD flags, DWORD shown) {
    ACMSTREAMHEADER header;
    UINT got;
    refill(target, reach);
    zero(&header, sizeof header);
    header.size = sizeof header;
    header.source = source;
    header.source_length = in;
    header.target = target;
    header.target_length = room;
    SetLastError(MARK);
    answer(" prepare", acmStreamPrepareHeader(stream, &header, 0));
    SetLastError(MARK);
    got = acmStreamConvert(stream, &header, flags);
    put(" ");
    answer(name, got);
    put_value(" used", header.source_used);
    put_value(" wrote", header.target_used);
    put_value(" status", header.status);
    put_value(" sum", sum_of(target, header.target_used));
    put_value(" after", target[header.target_used]);
    put("\r\n");
    if (header.target_used / 2 < shown) {
        shown = header.target_used / 2;
    }
    put_words("  words", target, shown);
    put("\r\n");
    acmStreamUnprepareHeader(stream, &header, 0);
}

static void sizes(HACMSTREAM stream, DWORD align) {
    DWORD lengths[8];
    DWORD i;
    lengths[0] = 0;
    lengths[1] = 1;
    lengths[2] = align - 1;
    lengths[3] = align;
    lengths[4] = align + 1;
    lengths[5] = 3 * align + 5;
    lengths[6] = 4000;
    lengths[7] = 100000;
    put(" sizes");
    for (i = 0; i < 8; i++) {
        DWORD out_bytes = 0x55555555;
        DWORD in_bytes = 0x55555555;
        UINT forward = acmStreamSize(stream, lengths[i], &out_bytes, 0);
        UINT back = acmStreamSize(stream, lengths[i], &in_bytes, DESTINATION);
        put(" ");
        put_hex(forward);
        put(":");
        put_hex(out_bytes);
        put("/");
        put_hex(back);
        put(":");
        put_hex(in_bytes);
    }
    put("\r\n");
}

/* 頭の番号 (IMA の段・MS の係数の組) を範囲に収めた乱数の塊。 */
static void blocks(const FORMAT *format, DWORD count) {
    DWORD align = format->words[6];
    DWORD channels = format->words[1];
    DWORD i;
    DWORD c;
    for (i = 0; i < count * align; i++) {
        source[i] = next();
    }
    for (i = 0; i < count; i++) {
        for (c = 0; c < channels; c++) {
            if (format->words[0] == TAG_IMA) {
                source[i * align + 4 * c + 2] %= 89;
                source[i * align + 4 * c + 3] = 0;
            } else {
                source[i * align + c] %= 7;
            }
        }
    }
}

static UINT open(HACMSTREAM *stream, const FORMAT *from, const FORMAT *to, DWORD flags) {
    UINT got;
    *stream = NULL;
    put_value("adpcm tag", from->words[0]);
    put_value(" channels", (DWORD)(from->words[1] * 16 + to->words[1]));
    put_value(" align", from->words[6]);
    put_value(" samples", from->words[9]);
    put_value(" rate", to->words[2]);
    put_value(" bits", to->words[7]);
    SetLastError(MARK);
    got = acmStreamOpen(stream, NULL, from, to, NULL, 0, 0, flags);
    answer(" open", got);
    put("\r\n");
    return got;
}

#endif
