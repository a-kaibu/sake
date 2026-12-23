/*
 * EnumSurfaces を呼び、渡された記述の並びを確かめて書く。
 *
 * 作れる面を形式つきで列挙すると、表示装置の持つ低い段のモードの数だけ同じ形式の組が並ぶので、組の並びと数を確かめて書く。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *ENUM)(void *self, DWORD flags, void *desc, void *context, void *call);

static DWORD called;
static DWORD shown;
/* 組の並びの、最初の三つの記述。 */
static DWORD firsts[3][31];
/* 渡された順の、照らす記述の番号 (0 から 2)。 */
static DWORD turn;
static DWORD repeats;
static DWORD offered;
static void *mine[8];
static DWORD mine_count;
static DWORD sizes[128];
static DWORD size_runs[128];
static DWORD size_count;

/* 大きさ・行の幅・面の番地のほかの語が同じか。何万回も呼ばれるので、一語ずつ分けて比べず、違いのビットを集める。
 * 記述の語は 27 か 31 で、先頭の 11 語の後は 4 の倍数。 */
static DWORD alike(const DWORD *a, const DWORD *b) {
    DWORD differ = (a[0] ^ b[0]) | (a[1] ^ b[1]) | (a[5] ^ b[5]) | (a[6] ^ b[6]) | (a[7] ^ b[7]) | (a[8] ^ b[8]) | (a[10] ^ b[10]);
    const DWORD *end = a + a[0] / 4;
    for (a += 11, b += 11; a < end; a += 4, b += 4) {
        differ |= (a[0] ^ b[0]) | (a[1] ^ b[1]) | (a[2] ^ b[2]) | (a[3] ^ b[3]);
    }
    return differ == 0;
}

static HRESULT WINAPI listed(void *surface, void *seen_desc, void *context) {
    const DWORD *words = seen_desc;
    DWORD i;
    (void)context;
    if (called < 3) {
        for (i = 0; i < 31; i++) {
            firsts[called][i] = i < words[0] / 4 ? words[i] : 0;
        }
    }
    repeats += alike(words, firsts[turn]);
    turn = turn == 2 ? 0 : turn + 1;
    if (size_count > 0 && sizes[size_count - 1] == (words[3] << 16 | words[2])) {
        size_runs[size_count - 1]++;
    } else if (size_count < 128) {
        sizes[size_count] = words[3] << 16 | words[2];
        size_runs[size_count] = 1;
        size_count++;
    }
    called++;
    offered += surface == NULL;
    if (called > shown) {
        if (surface != NULL) {
            release(surface);
        }
        return 1;
    }
    put(" [");
    if (surface == NULL) {
        put("null");
        for (i = 0; i < words[0] / 4; i++) {
            /* 主面の大きさは画面で決まるので書かない。 */
            if (words[i] != 0 && !((words[26] & 0x200) != 0 && (i == 2 || i == 3))) {
                char name[3] = {(char)('0' + i / 10), (char)('0' + i % 10), 0};
                word(name, words[i]);
            }
        }
    } else {
        for (i = 0; i < mine_count; i++) {
            if (mine[i] == surface) {
                put_hex(i);
            }
        }
        release(surface);
    }
    put("]");
    return 1;
}

static void reset(DWORD most) {
    called = 0;
    turn = 0;
    repeats = 0;
    offered = 0;
    size_count = 0;
    shown = most;
}

static void search(DWORD root, DWORD flags) {
    HRESULT hr = ((ENUM)SLOT(dd[root], 9))(dd[root], flags, desc, NULL, (void *)listed);
    word("hr", (DWORD)hr);
    if (offered == 0) {
        word("calls", called);
    } else {
        /* 大きさごとの数は、つないだ画面の持つモードの数で変わるので、どの大きさも同じ数かだけを書く。 */
        DWORD i;
        DWORD even = 1;
        for (i = 0; i < size_count; i++) {
            even &= size_runs[i] == size_runs[0];
        }
        word("sizes", size_count);
        word("many", size_runs[0] > 1);
        word("even", even);
        word("repeats", repeats == called);
    }
}
