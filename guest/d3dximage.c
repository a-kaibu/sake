/*
 * D3DXGetImageInfoFromFileInMemory (d3dx9_35.dll)。
 *
 * d3dximages.h の画像を渡し、答えと D3DXIMAGE_INFO の 7 語 (幅・高さ・奥行き・段・形式・資源の種類・ファイルの形式) を書く。
 * 欄は先に 0xcccccccc で埋め、書かれない欄を分かるようにする。途中で切った長さをすべて渡し、読める最も短い長さと
 * 読めた長さの数も書く。
 */
#include "out.h"
#include "guard.h"
#include "d3dximages.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI D3DXGetImageInfoFromFileInMemory(const void *data, DWORD size, DWORD *info);

/* 呼び出し一回の引数と答え。d3dx は途中で切った画像で例外を起こすことがあるので、guard.h の中で呼ぶ。 */
static const void *given;
static DWORD given_size;
static DWORD *given_info;
static HRESULT reply_code;

static void call(void) {
    reply_code = D3DXGetImageInfoFromFileInMemory(given, given_size, given_info);
}

/* 1 なら答え、0 なら例外 (番号は raised)。 */
static DWORD ask(const void *data, DWORD size, DWORD *info) {
    given = data;
    given_size = size;
    given_info = info;
    return escapes(call) == 0;
}

static void probe(const char *name, const void *data, DWORD size) {
    DWORD info[7], i;
    for (i = 0; i < 7; i++) {
        info[i] = 0xcccccccc;
    }
    put(name);
    put(" ");
    put_hex(size);
    put(" ");
    if (!ask(data, size, info)) {
        put("raises ");
        put_hex(raised);
        put("\r\n");
        return;
    }
    put_hex((DWORD)reply_code);
    for (i = 0; i < 7; i++) {
        put(" ");
        put_hex(info[i]);
    }
    put("\r\n");
}

/* 1 から全部の長さまで切って渡し、読める最も短い長さ、読めた数、例外になった最も短い長さと数を書く。 */
static void cuts(const struct image *image) {
    DWORD info[7], size, first = 0, count = 0, thrown = 0, throws = 0;
    for (size = 1; size <= image->size; size++) {
        if (!ask(image->bytes, size, info)) {
            thrown = throws == 0 ? size : thrown;
            throws++;
        } else if (reply_code >= 0) {
            first = count == 0 ? size : first;
            count++;
        }
    }
    put(image->name);
    put(".cut ");
    put_hex(first);
    put(" ");
    put_hex(count);
    put(" ");
    put_hex(thrown);
    put(" ");
    put_hex(throws);
    put("\r\n");
}

static void no_info(const char *name, const void *data, DWORD size) {
    if (ask(data, size, NULL)) {
        line(name, (DWORD)reply_code);
    } else {
        put(name);
        line(" raises", raised);
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dximage: start\r\n");
    for (i = 0; i < sizeof IMAGES / sizeof IMAGES[0]; i++) {
        const struct image *image = &IMAGES[i];
        probe(image->name, image->bytes, image->size);
        if (image->name[0] != 'j' && !(image->name[0] == 'p' && image->name[1] == 'p')) {
            cuts(image);
        }
    }
    probe("null", NULL, 100);
    probe("empty", IMAGES[0].bytes, 0);
    no_info("no_info", IMAGES[0].bytes, IMAGES[0].size);
    no_info("no_info_junk", "junk", 4);
    no_info("no_info_null", NULL, 4);
    no_info("no_info_empty", "junk", 0);
    for (i = 2; i < 5; i++) {
        DWORD size;
        for (size = 1; size <= IMAGES[i].size; size++) {
            probe(IMAGES[i].name, IMAGES[i].bytes, size);
        }
    }
    /* JPEG は長い方から切る。返ってこない長さがあればそこで終わる。 */
    for (i = 0; i < 2; i++) {
        DWORD size;
        for (size = IMAGES[i].size; size > 1; size--) {
            probe(IMAGES[i].name, IMAGES[i].bytes, size);
        }
    }
    put("d3dximage: end\r\n");
    ExitProcess(42);
}
