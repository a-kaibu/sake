/*
 * guest/crt/msvcrt/path.c (道を分ける・組み立てる関数) の証明 (CBMC。msvcrt.c と同じ動かし方)。Windows の結果と同じことは
 * guest/crtpath.golden・crtmake.golden が見る。ここでは任意の短い文字列と大きさで、部分の形と、入れ物の外へ書かないことを示す。
 */
#define SAKE_PROOF 1
#include "../msvcrt/internal.h"

DWORD nondet_dword(void);
size_t nondet_size(void);

static unsigned char mb_lead[256];
static int reports;

void invalid_parameter(void) {
    reports++;
}

void refuse(int error) {
    (void)error;
    reports++;
}

void set_errno(int value) {
    (void)value;
}

#include "../msvcrt/path.c"

/* 0 の無い 4 字までの文字列。後ろの二つは 0 なので、先行バイトで終わっても読みは止まる。 */
static size_t any_text(char *text, size_t most) {
    size_t length = nondet_size();
    size_t at;
    __CPROVER_assume(length <= most);
    for (at = 0; at < most + 2; at++) {
        text[at] = 0;
    }
    for (at = 0; at < length; at++) {
        text[at] = (char)nondet_dword();
        __CPROVER_assume(text[at] != 0);
    }
    return length;
}

static int apart(char c) {
    return c == '\\' || c == '/';
}

/* 範囲: msvcrt の C (CBMC)。多バイトでないコードページで、長さ 4 までの任意の道を分けた四つの部分は、つなぐと元の道になる。 */
/* cbmc::proof unwind(8) */
void msvcrt_split_parts(void) {
    char path[6];
    char drive[8];
    char place[8];
    char name[8];
    char kind[8];
    size_t length = any_text(path, 4);
    size_t used = 0;
    size_t at;
    int answer = _splitpath_s(path, drive, 8, place, 8, name, 8, kind, 8);
    __CPROVER_assert(answer == 0 && reports == 0, "入る大きさなら分けられる");
    for (at = 0; drive[at] != 0; at++) {
        __CPROVER_assert(used < length && drive[at] == path[used], "装置は元の道の始め");
        used++;
    }
    __CPROVER_assert(at == 0 || (at == 2 && drive[1] == ':'), "装置は一字と :");
    for (at = 0; place[at] != 0; at++) {
        __CPROVER_assert(used < length && place[at] == path[used], "場所はその続き");
        used++;
    }
    __CPROVER_assert(at == 0 || apart(place[at - 1]), "場所は区切りで終わる");
    for (at = 0; name[at] != 0; at++) {
        __CPROVER_assert(used < length && name[at] == path[used] && !apart(name[at]), "名前はその続きで、区切りは無い");
        used++;
    }
    for (at = 0; kind[at] != 0; at++) {
        __CPROVER_assert(used < length && kind[at] == path[used] && !apart(kind[at]), "拡張子は残り");
        __CPROVER_assert((at == 0) == (kind[at] == '.'), "拡張子の . は始めだけ");
        used++;
    }
    __CPROVER_assert(used == length, "余りは無い");
}

/* 範囲: msvcrt の C (CBMC)。任意の先行バイトの表・道・大きさで、大きさより先へは書かず、大きさがあれば中で終わる。 */
/* cbmc::proof unwind(257) */
void msvcrt_split_bounds(void) {
    char path[6];
    char parts[4][4];
    size_t sizes[4];
    int part;
    size_t at;
    int answer;
    for (at = 0; at < 256; at++) {
        mb_lead[at] = (unsigned char)(nondet_dword() & 1);
    }
    (void)any_text(path, 4);
    for (part = 0; part < 4; part++) {
        sizes[part] = nondet_size();
        __CPROVER_assume(sizes[part] <= 4);
        for (at = 0; at < 4; at++) {
            parts[part][at] = '~';
        }
    }
    answer = _splitpath_s(path, sizes[0] ? parts[0] : NULL, sizes[0], sizes[1] ? parts[1] : NULL, sizes[1], sizes[2] ? parts[2] : NULL, sizes[2], sizes[3] ? parts[3] : NULL, sizes[3]);
    __CPROVER_assert(answer == 0 || answer == ERANGE, "答えは 0 か ERANGE");
    for (part = 0; part < 4; part++) {
        int ended = 0;
        for (at = 0; at < 4; at++) {
            if (at >= sizes[part]) {
                __CPROVER_assert(parts[part][at] == '~', "大きさより先は変えない");
            }
            ended |= at < sizes[part] && parts[part][at] == 0;
        }
        __CPROVER_assert(sizes[part] == 0 || ended, "大きさの中で終わる");
    }
}

/* 範囲: msvcrt の C (CBMC)。2 字までの任意の部分を任意の大きさへ組み立てると、入れば区切りと . を足した列、入らなければ空の列と一度の知らせ。 */
/* cbmc::proof unwind(16) */
void msvcrt_make_bounds(void) {
    char drive[4];
    char place[4];
    char name[4];
    char kind[4];
    char path[12];
    char want[12];
    size_t size = nondet_size();
    size_t count = 0;
    size_t length;
    size_t at;
    int answer;
    (void)any_text(drive, 2);
    length = any_text(place, 2);
    (void)any_text(name, 2);
    (void)any_text(kind, 2);
    if (drive[0] != 0) {
        want[count++] = drive[0];
        want[count++] = ':';
    }
    for (at = 0; place[at] != 0; at++) {
        want[count++] = place[at];
    }
    if (length != 0 && !apart(place[length - 1])) {
        want[count++] = '\\';
    }
    for (at = 0; name[at] != 0; at++) {
        want[count++] = name[at];
    }
    if (kind[0] != 0 && kind[0] != '.') {
        want[count++] = '.';
    }
    for (at = 0; kind[at] != 0; at++) {
        want[count++] = kind[at];
    }
    __CPROVER_assume(size >= 1 && size <= 12);
    for (at = 0; at < 12; at++) {
        path[at] = '~';
    }
    answer = _makepath_s(path, size, drive, place, name, kind);
    if (count < size) {
        __CPROVER_assert(answer == 0 && reports == 0 && path[count] == 0, "入る");
        for (at = 0; at < count; at++) {
            __CPROVER_assert(path[at] == want[at], "順につなぐ");
        }
    } else {
        __CPROVER_assert(answer == ERANGE && reports == 1 && path[0] == 0, "入らない");
    }
    for (at = size; at < 12; at++) {
        __CPROVER_assert(path[at] == '~', "大きさより先は変えない");
    }
}
