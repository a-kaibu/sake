/*
 * 音の圧縮の流れの、ADPCM への圧縮の選び方 (実時間でないと言って開いたとき) と、頭を用意したままの流れを閉じる答えの縦断シナリオ。
 *
 * 書くもの: 実時間でない圧縮のブロックのバイト、奇数のフレームのブロック、一ブロックに満たない元を全てのブロックだけ使う変換、
 * 用意した頭が残るときの acmStreamClose と、その後で戻して閉じた答え、空の先の変換。
 */
#include "acmcodec.h"

#define NONREALTIME 4u

static void codec_format(FORMAT *format, WORD tag, WORD channels, WORD align) {
    if (tag == TAG_IMA) {
        ima_format(format, channels, 22050, align);
    } else {
        ms_format(format, channels, 22050, align);
    }
}

/* 元の `count` 標本を、乱数の歩み (`kind` が 0) か、ゆっくり変わる三角波 (1) か、乱数 (2) で埋める。 */
static void wave(int kind, DWORD count) {
    int level = 0;
    DWORD i;
    for (i = 0; i < count; i++) {
        int random = (short)(next() | next() << 8);
        if (kind == 0) {
            level += random / 64;
            level = level > 32767 ? 32767 : level < -32768 ? -32768 : level;
        } else if (kind == 1) {
            level = (int)(i % 64 < 32 ? i % 64 : 64 - i % 64) * 700 - 11000;
        } else {
            level = random;
        }
        source[2 * i] = (BYTE)level;
        source[2 * i + 1] = (BYTE)(level >> 8);
    }
}

static void pack(WORD tag, WORD channels, WORD align, DWORD flags) {
    static const char *const names[] = {"walk", "wave", "noise"};
    HACMSTREAM stream;
    FORMAT from;
    FORMAT to;
    DWORD whole;
    int kind;
    pcm_format(&from, channels, 22050, 16);
    codec_format(&to, tag, channels, align);
    whole = to.words[9] * (DWORD)from.words[6];
    put_value("mode align", align);
    put_value(" flags", flags);
    put("\r\n");
    if (open(&stream, &from, &to, flags) != 0) {
        return;
    }
    reach = 4u * align + 4;
    sizes(stream, whole);
    for (kind = 0; kind < 3; kind++) {
        wave(kind, 3 * to.words[9] * (DWORD)channels);
        convert(stream, names[kind], 3 * whole, sizeof target, START, 3u * align / 2);
    }
    wave(0, 3 * to.words[9] * (DWORD)channels);
    convert(stream, "partial", 2 * whole + 5 * from.words[6], sizeof target, 0, 3u * align / 2);
    convert(stream, "less.align", 5u * from.words[6], sizeof target, BLOCKALIGN, align / 2);
    convert(stream, "less", 5u * from.words[6], sizeof target, 0, align / 2);
    acmStreamClose(stream, 0);
}

static void closing(const char *name, const FORMAT *from, const FORMAT *to, DWORD room, int converted) {
    HACMSTREAM stream;
    ACMSTREAMHEADER header;
    DWORD size = 0;
    UINT got;
    put("closing ");
    put(name);
    put_value(" room", room);
    put_value(" converted", (DWORD)converted);
    put("\r\n");
    if (acmStreamOpen(&stream, NULL, from, to, NULL, 0, 0, 0) != 0) {
        return;
    }
    blocks(from, 2);
    zero(&header, sizeof header);
    header.size = sizeof header;
    header.source = source;
    header.source_length = 512;
    header.target = target;
    header.target_length = room;
    SetLastError(MARK);
    answer(" prepare", acmStreamPrepareHeader(stream, &header, 0));
    put_value(" status", header.status);
    put("\r\n");
    if (converted) {
        SetLastError(MARK);
        answer(" convert", acmStreamConvert(stream, &header, 0));
        put_value(" status", header.status);
        put_value(" used", header.source_used);
        put_value(" wrote", header.target_used);
        put("\r\n");
    }
    SetLastError(MARK);
    got = acmStreamClose(stream, 0);
    answer(" close", got);
    put("\r\n");
    if (got == 0) {
        return;
    }
    SetLastError(MARK);
    answer(" size", acmStreamSize(stream, 512, &size, 0));
    put_value(" size", size);
    put("\r\n");
    SetLastError(MARK);
    answer(" unprepare", acmStreamUnprepareHeader(stream, &header, 0));
    put_value(" status", header.status);
    put("\r\n");
    SetLastError(MARK);
    answer(" close", acmStreamClose(stream, 0));
    put("\r\n");
}

void entry(void) {
    static const WORD tags[] = {TAG_IMA, TAG_MS};
    FORMAT packed;
    FORMAT plain;
    FORMAT small;
    WORD channels;
    int i;
    int converted;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmmode: start\r\n");
    for (i = 0; i < 2; i++) {
        for (channels = 1; channels <= 2; channels++) {
            pack(tags[i], channels, (WORD)(36 * channels), NONREALTIME);
            pack(tags[i], channels, (WORD)(256 * channels), NONREALTIME);
            pack(tags[i], channels, (WORD)(36 * channels), 0);
        }
        pack(tags[i], 2, 71, 0);
        pack(tags[i], 2, 15, 0);
        pack(tags[i], 1, 8, 0);
    }
    pcm_format(&plain, 1, 22050, 16);
    pcm_format(&small, 1, 22050, 8);
    for (converted = 0; converted < 2; converted++) {
        for (i = 0; i < 2; i++) {
            codec_format(&packed, tags[i], 1, 256);
            closing("decode", &packed, &plain, 4096, converted);
            closing("decode", &packed, &plain, 0, converted);
            closing("encode", &plain, &packed, 4096, converted);
            closing("encode", &plain, &packed, 0, converted);
        }
        closing("plain", &plain, &small, 4096, converted);
        closing("plain", &plain, &small, 0, converted);
    }
    put("acmmode: end\r\n");
    ExitProcess(42);
}
