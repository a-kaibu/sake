/*
 * 指し先を隠す関数の縦断シナリオ (kernel32 の EncodePointer・DecodePointer)。MSVC の C のランタイム
 * (FVP・NeXAS・Yuka の体験版) は起動で関数の指し先をこれで隠して持つ。
 *
 * cookie はプロセスごとに変わるので、隠した値そのものは書かず、次の性質だけを書く:
 * - 戻すと元に戻るか (Decode(Encode(p)) と Encode(Decode(p)))、同じ値は同じに隠れるか。
 * - 隠した値の形: Encode(p) ^ Encode(0) が p をある量 r だけ右へ回した値で、Encode(0) を r だけ左へ回した
 *   cookie の下位 5 ビットが r か (隠した値 = (p ^ cookie) を cookie の下位 5 ビットだけ右へ回したもの)。
 * - 最後のエラーを変えるか。
 */
#include "out.h"

IMPORT void *WINAPI EncodePointer(void *pointer);
IMPORT void *WINAPI DecodePointer(void *pointer);

#define MARK 1234u

static DWORD encode(DWORD value) {
    return (DWORD)EncodePointer((void *)value);
}

static DWORD decode(DWORD value) {
    return (DWORD)DecodePointer((void *)value);
}

static DWORD rotr(DWORD value, DWORD by) {
    by &= 31u;
    return by == 0 ? value : (value >> by) | (value << (32u - by));
}

static DWORD rotl(DWORD value, DWORD by) {
    by &= 31u;
    return by == 0 ? value : (value << by) | (value >> (32u - by));
}

static const DWORD samples[] = {0u, 1u, 0x00401000u, 0x12345678u, 0x80000000u, 0xFFFFFFFFu};

void entry(void) {
    DWORD i;
    DWORD round = 1;
    DWORD stable = 1;
    DWORD shape = 1;
    DWORD zero = encode(0);
    DWORD found = 32;
    DWORD by;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pointer: start\r\n");

    SetLastError(MARK);
    (void)encode(0x12345678u);
    line("encode.error", GetLastError());
    SetLastError(MARK);
    (void)decode(0x12345678u);
    line("decode.error", GetLastError());

    for (i = 0; i < sizeof(samples) / sizeof(samples[0]); i++) {
        DWORD p = samples[i];
        if (decode(encode(p)) != p || encode(decode(p)) != p) {
            round = 0;
        }
        if (encode(p) != encode(p)) {
            stable = 0;
        }
    }
    line("round_trip", round);
    line("stable", stable);

    /* 0x12345678 の 32 通りの回し方は全て違うので、r は一つに決まる。 */
    for (by = 0; by < 32u; by++) {
        if (rotr(0x12345678u, by) == (encode(0x12345678u) ^ zero)) {
            found = by;
        }
    }
    line("shape.rotation_found", found < 32u ? 1u : 0u);
    for (i = 0; i < sizeof(samples) / sizeof(samples[0]); i++) {
        if ((encode(samples[i]) ^ zero) != rotr(samples[i], found)) {
            shape = 0;
        }
    }
    line("shape.xor_rotate", shape);
    line("shape.rotation_is_cookie_low5", (rotl(zero, found) & 31u) == found ? 1u : 0u);

    put("pointer: end\r\n");
    ExitProcess(42);
}
