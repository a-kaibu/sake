/*
 * 音の圧縮の PCM の変換 (msacm32.dll の中の駆動部) の縦断シナリオ。古い体験版は、8 ビットや一つのチャンネルの WAVE を、出力の形式へ
 * acmStreamConvert で直す。
 *
 * 書くもの: ビット数・チャンネルの変換の境の値、標本化周波数の組ごとに出力の各フレームが入力のどのフレームから来るか (入力の値がフレームの
 * 番号)、使った長さと書いた長さ、acmStreamSize の両方の向き、入力を二度に分けたときの続き方、出力が足りないとき。
 */
#include "acm.h"

static BYTE source[4096];
static BYTE target[16384];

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
    put_value(" status", header.status);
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

static HACMSTREAM open(WORD channels, DWORD rate, WORD bits, WORD channels2, DWORD rate2, WORD bits2) {
    FORMAT from;
    FORMAT to;
    HACMSTREAM stream = NULL;
    pcm_format(&from, channels, rate, bits);
    pcm_format(&to, channels2, rate2, bits2);
    put_value("pcm from", rate);
    put_value(" to", rate2);
    put_value(" channels", (DWORD)(channels * 16 + channels2));
    put_value(" bits", (DWORD)(bits * 256 + bits2));
    SetLastError(MARK);
    answer(" open", acmStreamOpen(&stream, NULL, &from, &to, NULL, 0, 0, NONREALTIME));
    put("\r\n");
    return stream;
}

static void sizes(HACMSTREAM stream) {
    static const DWORD lengths[] = {0, 1, 2, 3, 4, 7, 64, 1000, 44100, 88200};
    DWORD i;
    put(" sizes");
    for (i = 0; i < sizeof lengths / sizeof lengths[0]; i++) {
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

/* 境の値を並べた 16 ビットの入力。 */
static void edges(void) {
    static const short values[] = {0, 1, -1, 127, 128, 255, 256, -127, -128, -129, -255, -256, -257, 32767, -32768, 32640, 32639, 16384, -16384, 20000, 20000, -20000, -20000, 100, 3, 2, 5, 4, -3, -2, 32767, 32767};
    int i;
    for (i = 0; i < 32; i++) {
        source[2 * i] = (BYTE)values[i];
        source[2 * i + 1] = (BYTE)((WORD)values[i] >> 8);
    }
}

static void bits(void) {
    static const WORD kinds[] = {8, 16};
    int from_bits;
    int to_bits;
    WORD from;
    WORD to;
    int i;
    for (from_bits = 0; from_bits < 2; from_bits++) {
        for (to_bits = 0; to_bits < 2; to_bits++) {
            for (from = 1; from <= 2; from++) {
                for (to = 1; to <= 2; to++) {
                    HACMSTREAM stream = open(from, 22050, kinds[from_bits], to, 22050, kinds[to_bits]);
                    if (stream == NULL) {
                        continue;
                    }
                    if (from_bits == 0) {
                        for (i = 0; i < 256; i++) {
                            source[i] = (BYTE)(i * 37);
                        }
                    } else {
                        edges();
                    }
                    sizes(stream);
                    convert(stream, "convert", from_bits == 0 ? 256 : 64, sizeof target, 0, 256);
                    acmStreamClose(stream, 0);
                }
            }
        }
    }
}

static void rate(DWORD from, DWORD to) {
    HACMSTREAM stream = open(1, from, 16, 1, to, 16);
    int i;
    if (stream == NULL) {
        return;
    }
    for (i = 0; i < 2048; i++) {
        source[2 * i] = (BYTE)i;
        source[2 * i + 1] = (BYTE)(i >> 8);
    }
    sizes(stream);
    convert(stream, "convert", 128, sizeof target, START | END, 400);
    convert(stream, "long", 4096, sizeof target, 0, 0);
    convert(stream, "align", 101, sizeof target, BLOCKALIGN, 0);
    convert(stream, "tail", 101, sizeof target, 0, 0);
    convert(stream, "short", 128, 50, 0, 40);
    acmStreamClose(stream, 0);
}

void entry(void) {
    static const DWORD rates[] = {8000, 11025, 16000, 22050, 32000, 44100, 48000};
    HACMSTREAM stream;
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmpcm: start\r\n");
    bits();
    for (i = 0; i < sizeof rates / sizeof rates[0]; i++) {
        for (j = 0; j < sizeof rates / sizeof rates[0]; j++) {
            if (i != j) {
                rate(rates[i], rates[j]);
            }
        }
    }
    rate(1, 48000);
    rate(48000, 1);
    rate(12345, 12346);
    rate(96000, 44100);
    rate(44100, 192000);
    rate(3, 7);
    rate(7, 3);
    /* ビット数・チャンネル・周波数を一度に変える。 */
    stream = open(1, 11025, 8, 2, 44100, 16);
    convert(stream, "mixed", 60, sizeof target, 0, 200);
    acmStreamClose(stream, 0);
    stream = open(2, 44100, 16, 1, 22050, 8);
    edges();
    convert(stream, "mixed", 64, sizeof target, 0, 200);
    acmStreamClose(stream, 0);
    stream = open(2, 22050, 8, 2, 48000, 8);
    convert(stream, "mixed", 60, sizeof target, 0, 200);
    acmStreamClose(stream, 0);
    put("acmpcm: end\r\n");
    ExitProcess(42);
}
