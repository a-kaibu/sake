/*
 * 音の圧縮の ADPCM の復号 (imaadp32.acm・msadp32.acm) の縦断シナリオ。体験版 4907 (FVP) は声を IMA ADPCM で持ち、
 * acmStreamConvert で 16 ビットの PCM にする。
 *
 * 書くもの: 塊の大きさとチャンネルごとの答え、決まった乱数の塊を復号した標本、番号の外れた頭のある塊、途中で終わる塊、出力が足りないとき、
 * 他のビット数・周波数・チャンネルへの変換を開けるか、標準でない係数と塊の標本の数。
 */
#include "acmcodec.h"

static void decode(const FORMAT *from, WORD channels, DWORD rate, WORD bits) {
    HACMSTREAM stream;
    FORMAT to;
    DWORD align = from->words[6];
    DWORD whole = from->words[9] * 2u * channels;
    pcm_format(&to, channels, rate, bits);
    if (open(&stream, from, &to, 0) != 0) {
        return;
    }
    reach = 16 * align + 4;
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
