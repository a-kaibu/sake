/*
 * ADPCM の駆動部が受ける、周波数とブロックの大きさと nAvgBytesPerSec の縦断シナリオ (acmStreamOpen の問い)。
 *
 * 書くもの: 二つの ADPCM の圧縮と復号を、チャンネルの数と周波数ごとに、ブロックの大きさを変えて開けるかの答えと最後のエラー。
 * 続けて、256 バイトのブロックの nAvgBytesPerSec をずらした答えと、他の形式の周波数だけが違う答え。
 */
#include "acm.h"

#define QUERY 1u

static const WORD aligns[] = {36, 128, 256, 512, 1024, 2048};
static const int shifts[] = {-4000, -2, -1, 0, 1, 2, 4000};

static void codec_format(FORMAT *format, WORD tag, WORD channels, DWORD rate, WORD align) {
    if (tag == TAG_IMA) {
        ima_format(format, channels, rate, align);
    } else {
        ms_format(format, channels, rate, align);
    }
}

static void asked(int pack, const FORMAT *plain, const FORMAT *codec) {
    UINT got;
    SetLastError(MARK);
    got = acmStreamOpen(NULL, NULL, pack ? plain : codec, pack ? codec : plain, NULL, 0, 0, QUERY);
    put(" ");
    put_hex(got);
    if (GetLastError() != 0) {
        put_value(":error", GetLastError());
    }
}

static void row(int pack, WORD tag, WORD channels, DWORD rate, WORD bits) {
    FORMAT plain;
    FORMAT codec;
    int i;
    pcm_format(&plain, channels, rate, bits);
    put(pack ? "pack" : "unpack");
    put_value(" tag", tag);
    put_value(" channels", channels);
    put_value(" rate", rate);
    put_value(" bits", bits);
    put_value(" align", 0);
    for (i = 0; i < 6; i++) {
        codec_format(&codec, tag, channels, rate, (WORD)(aligns[i] * channels));
        asked(pack, &plain, &codec);
    }
    put(" average");
    for (i = 0; i < 7; i++) {
        DWORD average;
        codec_format(&codec, tag, channels, rate, (WORD)(256 * channels));
        average = codec.words[4] + ((DWORD)codec.words[5] << 16) + (DWORD)shifts[i];
        codec.words[4] = (WORD)average;
        codec.words[5] = (WORD)(average >> 16);
        asked(pack, &plain, &codec);
    }
    put(" slower");
    codec_format(&codec, tag, channels, rate + 1, (WORD)(256 * channels));
    asked(pack, &plain, &codec);
    put("\r\n");
}

void entry(void) {
    static const DWORD rates[] = {1, 4000, 7999, 8000, 8001, 11025, 12000, 16000, 22050, 32000, 44100, 48000, 96000};
    static const WORD tags[] = {TAG_IMA, TAG_MS};
    int pack;
    int i;
    int k;
    WORD channels;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmrates: start\r\n");
    for (pack = 0; pack < 2; pack++) {
        for (k = 0; k < 2; k++) {
            for (channels = 1; channels <= 2; channels++) {
                for (i = 0; i < 13; i++) {
                    row(pack, tags[k], channels, rates[i], 16);
                    if (i == 3) {
                        row(pack, tags[k], channels, rates[i], 8);
                    }
                }
            }
        }
    }
    put("acmrates: end\r\n");
    ExitProcess(42);
}
