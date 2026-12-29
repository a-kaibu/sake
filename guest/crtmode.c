/*
 * msvcrt.dll の fopen の開き方の字の並び (閉じるときに消す D は、二つ続けたときだけを crtopened.c で測る)。無いファイルを開き、読めた並びは無いファイルの errno (2)、読めない並びは EINVAL になる。
 *
 * `first.<字>=` は一字だけの開き方、`<頭>.<次の字>=` は頭の後に 0 から 2 字を続けた開き方。答えは、続ける字ごとに
 * `.` (errno 2)、`?` (EINVAL と引数の誤りの知らせ)、`!` (他) を並べる。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define UNIT char
#define ROOM 8
#include "safecall.h"

static const char TAILS[21] = {'+', 'b', 't', 'c', 'n', 'N', 'S', 'R', 'T', 'r', 'w', 'a', 'x', ',', ' ', '=', 'z', '0', '-', 'F', 'u'};

static char tried(const char *mode) {
    begin();
    if (fopen("crtmode.none", mode) != NULL) {
        return 'o';
    }
    return *_errno() == 2 && notices == 0 ? '.' : *_errno() == 22 && notices == 1 ? '?' : '!';
}

/* head の後に、TAILS の 0 から 2 字。 */
static void tails(const char *head) {
    char mode[16];
    DWORD length = strlen(head), first, second;
    strcpy(mode, head);
    add_text(head);
    add('=');
    add(tried(mode));
    finish();
    for (first = 0; first < 21; first++) {
        mode[length] = TAILS[first];
        mode[length + 1] = 0;
        add_text(mode);
        add('=');
        add(tried(mode));
        add(' ');
        for (second = 0; second < 21; second++) {
            mode[length + 1] = TAILS[second];
            mode[length + 2] = 0;
            add(tried(mode));
        }
        finish();
    }
}

void entry(void) {
    static const char *const CODED[23] = {
        "r,ccs=UTF-8", "r, ccs=UTF-8", "r,ccs =UTF-8", "r,ccs= UTF-8", "r , ccs = UTF-8 ", "r,ccs=utf-8", "r,CCS=UTF-8", "r,ccs=UTF-8x",
        "r,ccs=UTF-8 ", "r,ccs=UTF-16LE", "r,ccs=UTF-16BE", "r,ccs=utf-16le", "r,ccs=UNICODE", "r,ccs=unicode", "r,ccs=UTF8", "r,ccs=",
        "r,ccs", "rb,ccs=UTF-8", "rt,ccs=UTF-8", "r+,ccs=UTF-8", "rccs=UTF-8", "r ccs=UTF-8", "rbb,ccs=UTF-8",
    };
    static const char *const HEADS[6] = {"r", "r+", "rb", "rS", "rc", "  r"};
    DWORD at;
    char one[2] = {0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtmode: start\r\n");
    AddVectoredExceptionHandler(1, noticed);
    add_text("first=");
    for (at = 0x20; at < 0x7F; at++) {
        if (at != 'w' && at != 'a') {
            one[0] = (char)at;
            add(tried(one));
        }
    }
    finish();
    for (at = 0; at < 6; at++) {
        tails(HEADS[at]);
    }
    for (at = 0; at < 23; at++) {
        add_text(CODED[at]);
        add('=');
        add(tried(CODED[at]));
        finish();
    }
    put("crtmode: end\r\n");
    ExitProcess(42);
}
