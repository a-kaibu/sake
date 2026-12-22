/*
 * 音の圧縮の ADPCM の復号 (imaadp32.acm・msadp32.acm) の縦断シナリオ。体験版 4907 (FVP) は声を IMA ADPCM で持ち、
 * acmStreamConvert で 16 ビットの PCM にする。
 *
 * 書くもの: 塊の大きさとチャンネルごとの答え、決まった乱数の塊を復号した標本、番号の外れた頭のある塊、途中で終わる塊、出力が足りないとき、
 * 他のビット数・周波数・チャンネルへの変換を開けるか、標準でない係数と塊の標本の数。
 */
#include "acm.h"

static BYTE source[8192];
static BYTE target[40000];
static DWORD state = 12345;

static BYTE next(void) {
    state = state * 1103515245u + 12345u;
    return (BYTE)(state >> 16);
}

static void convert(HACMSTREAM stream, const char *name, DWORD in, DWORD room, DWORD flags, DWORD shown) {
    ACMSTREAMHEADER header;
    UINT got;
    DWORD i;
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0xCC;
    }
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

static void decode(const FORMAT *from, WORD channels, DWORD rate, WORD bits) {
    HACMSTREAM stream;
    FORMAT to;
    DWORD align = from->words[6];
    DWORD whole = from->words[9] * 2u * channels;
    pcm_format(&to, channels, rate, bits);
    if (open(&stream, from, &to, 0) != 0) {
        return;
    }
    sizes(stream, align);
    blocks(from, 4);
    convert(stream, "convert", 4 * align, sizeof target, BLOCKALIGN, 60);
    convert(stream, "partial", 2 * align + align / 2, sizeof target, 0, 0);
    convert(stream, "partial.align", 2 * align + align / 2, sizeof target, BLOCKALIGN, 0);
    convert(stream, "partial.start", align / 2, sizeof target, START | END, 16);
    convert(stream, "header", 3, sizeof target, 0, 4);
    convert(stream, "room", 4 * align, whole + 10, 0, 0);
    convert(stream, "room.short", 4 * align, whole - 2, 0, 4);
    if (from->words[0] == TAG_IMA) {
        source[align + 2] = 89;
    } else {
        source[align] = 7;
    }
    convert(stream, "bad.second", 4 * align, sizeof target, 0, 4);
    if (from->words[0] == TAG_IMA) {
        source[2] = 200;
    } else {
        source[0] = 200;
    }
    convert(stream, "bad.first", 4 * align, sizeof target, 0, 4);
    acmStreamClose(stream, 0);
}

static void refused(const FORMAT *from, WORD channels, DWORD rate, WORD bits) {
    HACMSTREAM stream;
    FORMAT to;
    pcm_format(&to, channels, rate, bits);
    if (open(&stream, from, &to, 0) == 0) {
        acmStreamClose(stream, 0);
    }
}

void entry(void) {
    static const WORD aligns[] = {36, 256, 512, 1024};
    FORMAT from;
    WORD channels;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmadpcm: start\r\n");
    for (channels = 1; channels <= 2; channels++) {
        for (i = 0; i < 4; i++) {
            ima_format(&from, channels, 22050, (WORD)(aligns[i] * channels));
            decode(&from, channels, 22050, 16);
            ms_format(&from, channels, 22050, (WORD)(aligns[i] * channels));
            decode(&from, channels, 22050, 16);
        }
        ima_format(&from, channels, 22050, (WORD)(256 * channels));
        refused(&from, channels, 22050, 8);
        refused(&from, channels, 44100, 16);
        refused(&from, (WORD)(3 - channels), 22050, 16);
        ms_format(&from, channels, 22050, (WORD)(256 * channels));
        refused(&from, channels, 22050, 8);
        refused(&from, channels, 44100, 16);
        refused(&from, (WORD)(3 - channels), 22050, 16);
    }
    /* 標準でない欄。 */
    ima_format(&from, 1, 22050, 256);
    from.words[9] = 100;
    refused(&from, 1, 22050, 16);
    from.words[9] = 505;
    from.words[8] = 0;
    refused(&from, 1, 22050, 16);
    from.words[8] = 2;
    from.words[7] = 3;
    refused(&from, 1, 22050, 16);
    from.words[7] = 4;
    from.words[4] = 0;
    refused(&from, 1, 22050, 16);
    ima_format(&from, 1, 22050, 256);
    from.words[6] = 255;
    refused(&from, 1, 22050, 16);
    ima_format(&from, 1, 22050, 4);
    refused(&from, 1, 22050, 16);
    ms_format(&from, 1, 22050, 256);
    from.words[9] = 100;
    refused(&from, 1, 22050, 16);
    ms_format(&from, 1, 22050, 256);
    from.words[10] = 6;
    refused(&from, 1, 22050, 16);
    ms_format(&from, 1, 22050, 256);
    from.words[11] = 255;
    refused(&from, 1, 22050, 16);
    ms_format(&from, 1, 22050, 256);
    from.words[8] = 4;
    refused(&from, 1, 22050, 16);
    put("acmadpcm: end\r\n");
    ExitProcess(42);
}
