/*
 * crypt32 の CryptStringToBinaryA に、部品を並べた全ての文字列を読ませる格子の書き方。guest/cryptgrid.c と guest/cryptline.c が使う。
 *
 * 一行は `<印><番号>=<部品の並び> <書式ごとの答え>...`。一つの答えは、読めれば `<使った書式>:<バイト>`、読めなければ `-` と書かれたバイト。
 * [`shown_from`] より前のバイトは省く。長さがバイトの数と違えば `#<長さ>`、飛ばした字が在れば `+<字数>`、最後のエラーが読めて 1234・読めずに 0xd でなければ `!<16 進>` を足す。
 */
#pragma once
#include "cryptrow.h"

IMPORT BOOL WINAPI CryptStringToBinaryA(const char *text, DWORD count, DWORD flags, unsigned char *bytes, DWORD *size, DWORD *skip, DWORD *used);

#define ROOM 32u
#define STRICT 0x20000000u

/* 答えに書く最初のバイトの位置 (前置きから決まるバイトは省く)。 */
static DWORD shown_from = 0;

static BOOL answer(const char *text, DWORD format) {
    unsigned char bytes[ROOM];
    DWORD size = ROOM;
    DWORD skip = 0;
    DWORD used = 0;
    DWORD error, written, i;
    BOOL got;
    for (i = 0; i < ROOM; i++) {
        bytes[i] = '#';
    }
    SetLastError(MARK);
    got = CryptStringToBinaryA(text, 0, format, bytes, &size, &skip, &used);
    error = GetLastError();
    for (written = 0; written < ROOM && bytes[written] != '#'; written++) {
    }
    add_text(" ");
    if (got) {
        add_number(used);
        add_text(":");
    } else {
        add_text("-");
    }
    for (i = shown_from; i < written; i++) {
        add_hex(bytes[i], 2);
    }
    if (size != (got ? written : ROOM)) {
        add_text("#");
        add_number(size);
    }
    if (skip != 0) {
        add_text("+");
        add_number(skip);
    }
    if (error != (got ? MARK : 0xDu)) {
        add_text("!");
        add_number(error);
    }
    return got;
}

/* 組み立てた行を、書かずに捨てる。 */
static void drop(void) {
    filled = 0;
}

/*
 * `head` と `tail` の間に `parts` を 1 つから `most` 個まで並べた全ての文字列。行には間の部品だけを書く。`sparse` なら、どの書式でも読めない行は書かず、終わりに読めない行の数を
 * `<印>.none=` で書く。
 */
static void grid(char mark, const char *head, const char *tail, const char *const *parts, DWORD kinds, DWORD most, const DWORD *formats, DWORD count, BOOL sparse) {
    DWORD size, i, j, total = kinds, number = 0, none = 0;
    for (size = 1; size <= most; size++) {
        for (i = 0; i < total; i++) {
            char text[160];
            DWORD at = 0;
            DWORD body, end;
            DWORD weight = total / kinds;
            BOOL any = FALSE;
            const char *part = head;
            while (*part != 0) {
                text[at++] = *part++;
            }
            body = at;
            for (j = 0; j < size; j++) {
                part = parts[i / weight % kinds];
                while (*part != 0) {
                    text[at++] = *part++;
                }
                weight /= kinds;
            }
            end = at;
            for (part = tail; *part != 0; part++) {
                text[at++] = *part;
            }
            text[at] = 0;
            add(mark);
            add_number(number++);
            add_text("=");
            for (j = body; j < end; j++) {
                add_unit((unsigned char)text[j]);
            }
            for (j = 0; j < count; j++) {
                any |= answer(text, formats[j]);
            }
            if (sparse && !any) {
                none++;
                drop();
            } else {
                finish();
            }
        }
        total *= kinds;
    }
    if (sparse) {
        add(mark);
        add_text(".none=");
        add_number(none);
        finish();
    }
}
