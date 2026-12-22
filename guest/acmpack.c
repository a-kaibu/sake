/*
 * 音の圧縮の ADPCM の駆動部 (imaadp32.acm・msadp32.acm) の、8 ビットへの復号と、PCM からの圧縮の縦断シナリオ。
 *
 * 書くもの: 8 ビットへ復号した標本、無音・坂・乱数の歩み・乱数・方形波を圧縮したブロックのバイト、途中で終わる元と足りない出力先、
 * 大きさの両方の向き、流れの関数ごとの最後のエラー。
 */
#include "acmcodec.h"

static void codec_format(FORMAT *format, WORD tag, WORD channels, WORD align) {
    if (tag == TAG_IMA) {
        ima_format(format, channels, 22050, align);
    } else {
        ms_format(format, channels, 22050, align);
    }
}

static void lower(WORD tag, WORD channels, WORD align) {
    HACMSTREAM stream;
    FORMAT from;
    FORMAT to;
    codec_format(&from, tag, channels, align);
    pcm_format(&to, channels, 22050, 8);
    if (open(&stream, &from, &to, 0) != 0) {
        return;
    }
    reach = 16u * align + 4;
    sizes(stream, align);
    blocks(&from, 4);
    convert(stream, "convert", 4u * align, sizeof target, BLOCKALIGN, 60);
    convert(stream, "partial", 2u * align + align / 2, sizeof target, 0, 0);
    convert(stream, "room", 4u * align, 101, 0, 0);
    acmStreamClose(stream, 0);
}

/* 元の `count` 標本を `kind` の形で埋める。 */
static void wave(int kind, DWORD count, WORD bits) {
    int level = 0;
    DWORD i;
    for (i = 0; i < count; i++) {
        int random = (short)(next() | next() << 8);
        switch (kind) {
        case 0:
            level = 0;
            break;
        case 1:
            level = (int)(i * 100) - 5000;
            break;
        case 2:
            level += random / 32;
            level = level > 32767 ? 32767 : level < -32768 ? -32768 : level;
            break;
        case 3:
            level = random;
            break;
        default:
            level = i / 8 % 2 != 0 ? 32767 : -32768;
            break;
        }
        if (bits == 8) {
            source[i] = (BYTE)((level >> 8) + 128);
        } else {
            source[2 * i] = (BYTE)level;
            source[2 * i + 1] = (BYTE)(level >> 8);
        }
    }
}

static void pack(WORD tag, WORD channels, WORD bits, WORD align) {
    static const char *const names[] = {"zero", "ramp", "walk", "noise", "square"};
    HACMSTREAM stream;
    FORMAT from;
    FORMAT to;
    DWORD whole;
    int kind;
    pcm_format(&from, channels, 22050, bits);
    codec_format(&to, tag, channels, align);
    whole = to.words[9] * (DWORD)from.words[6];
    put_value("pack align", align);
    put("\r\n");
    if (open(&stream, &from, &to, 0) != 0) {
        return;
    }
    reach = 4u * align + 4;
    sizes(stream, whole);
    for (kind = 0; kind < 5; kind++) {
        wave(kind, 3 * to.words[9] * (DWORD)channels, bits);
        convert(stream, names[kind], 3 * whole, sizeof target, 0, 3u * align / 2);
    }
    wave(2, 3 * to.words[9] * (DWORD)channels, bits);
    convert(stream, "start", 3 * whole, sizeof target, START, 3u * align / 2);
    convert(stream, "partial", 2 * whole + whole / 2, sizeof target, 0, 3u * align / 2);
    convert(stream, "partial.align", 2 * whole + whole / 2, sizeof target, BLOCKALIGN, 0);
    convert(stream, "partial.end", 2 * whole + whole / 2, sizeof target, END, 0);
    convert(stream, "partial.start", whole / 2, sizeof target, START | END, 0);
    convert(stream, "few", 3u * from.words[6], sizeof target, 0, align / 2);
    convert(stream, "one", from.words[6], sizeof target, 0, align / 2);
    convert(stream, "odd", whole + 1, sizeof target, 0, 0);
    convert(stream, "room", 3 * whole, 2u * align + align / 2, 0, 0);
    convert(stream, "room.short", 3 * whole, align - 1u, 0, 0);
    acmStreamClose(stream, 0);
}

static void errors(WORD tag) {
    HACMSTREAM stream;
    ACMSTREAMHEADER header;
    FORMAT from;
    FORMAT to;
    DWORD size = 0;
    codec_format(&from, tag, 1, 256);
    pcm_format(&to, 1, 22050, 16);
    if (open(&stream, &from, &to, 0) != 0) {
        return;
    }
    zero(&header, sizeof header);
    header.size = sizeof header;
    header.source = source;
    header.source_length = 512;
    header.target = target;
    header.target_length = sizeof target;
    SetLastError(MARK);
    answer("size", acmStreamSize(stream, 1000, &size, 0));
    put("\r\n");
    SetLastError(MARK);
    answer("size.few", acmStreamSize(stream, 1, &size, 0));
    put("\r\n");
    acmStreamPrepareHeader(stream, &header, 0);
    SetLastError(MARK);
    answer("again", acmStreamPrepareHeader(stream, &header, 0));
    put("\r\n");
    SetLastError(MARK);
    answer("flag", acmStreamConvert(stream, &header, 0x100));
    put("\r\n");
    header.target = target + 4;
    SetLastError(MARK);
    answer("moved", acmStreamConvert(stream, &header, 0));
    put("\r\n");
    header.target = target;
    header.source_length = 100;
    SetLastError(MARK);
    answer("few", acmStreamConvert(stream, &header, 0));
    put_value(" used", header.source_used);
    put_value(" wrote", header.target_used);
    put("\r\n");
    header.source_length = 512;
    SetLastError(MARK);
    answer("reset", acmStreamReset(stream, 0));
    put("\r\n");
    SetLastError(MARK);
    answer("unprepare", acmStreamUnprepareHeader(stream, &header, 0));
    put("\r\n");
    header.target_length = 0;
    SetLastError(MARK);
    answer("prepare.noroom", acmStreamPrepareHeader(stream, &header, 0));
    put_value(" status", header.status);
    put("\r\n");
    SetLastError(MARK);
    answer("close", acmStreamClose(stream, 0));
    put("\r\n");
}

void entry(void) {
    static const WORD tags[] = {TAG_IMA, TAG_MS};
    WORD channels;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmpack: start\r\n");
    for (i = 0; i < 2; i++) {
        for (channels = 1; channels <= 2; channels++) {
            lower(tags[i], channels, (WORD)(36 * channels));
            lower(tags[i], channels, (WORD)(256 * channels));
            pack(tags[i], channels, 16, (WORD)(36 * channels));
            pack(tags[i], channels, 8, (WORD)(36 * channels));
            pack(tags[i], channels, 16, (WORD)(256 * channels));
        }
        errors(tags[i]);
    }
    put("acmpack: end\r\n");
    ExitProcess(42);
}
