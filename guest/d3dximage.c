/*
 * D3DXGetImageInfoFromFile{InMemory,A,W} (d3dx9_35.dll)。
 *
 * d3dximages.h の画像を渡し、答えと D3DXIMAGE_INFO の 7 語 (幅・高さ・奥行き・段・形式・資源の種類・ファイルの形式) を書く。
 * 欄は先に 0xcccccccc で埋め、書かれない欄を分かるようにする。途中で切った長さをすべて渡し、読める最も短い長さと
 * 読めた長さの数も書く。d3dx が渡した長さを越えて読む画像 (JPEG と、コメントのある PPM) は、長さを選んで渡す。
 */
#include "out.h"
#include "guard.h"
#include "d3dximages.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI D3DXGetImageInfoFromFileInMemory(const void *data, DWORD size, DWORD *info);
IMPORT HRESULT WINAPI D3DXGetImageInfoFromFileA(const char *path, DWORD *info);
IMPORT HRESULT WINAPI D3DXGetImageInfoFromFileW(const unsigned short *path, DWORD *info);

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

static int same(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void of_file(const char *name, const char *path, const unsigned short *wide) {
    DWORD info[7], i;
    HRESULT result;
    for (i = 0; i < 7; i++) {
        info[i] = 0xcccccccc;
    }
    SetLastError(0);
    result = wide == NULL ? D3DXGetImageInfoFromFileA(path, info) : D3DXGetImageInfoFromFileW(wide, info);
    line(name, GetLastError());
    put(name);
    put(" ");
    put_hex((DWORD)result);
    for (i = 0; i < 7; i++) {
        put(" ");
        put_hex(info[i]);
    }
    put("\r\n");
}

/* 画像・画像でないもの・空のファイルと、無いファイル。 */
static void files(void) {
    static const char *const NAMES[] = {"sake_image.bin", "sake_image_junk.bin", "sake_image_empty.bin"};
    static const unsigned short WIDE[] = {'s', 'a', 'k', 'e', '_', 'i', 'm', 'a', 'g', 'e', '.', 'b', 'i', 'n', 0};
    static const unsigned short MISSING[] = {'n', 'o', 'n', 'e', 0};
    DWORD i, written;
    for (i = 0; i < 3; i++) {
        HANDLE file = CreateFileA(NAMES[i], 0x40000000, 0, NULL, 2, 0x80, NULL);
        WriteFile(file, i == 0 ? (const void *)IMAGES[0].bytes : "junk", i == 0 ? IMAGES[0].size : i == 1 ? 4 : 0,
            &written, NULL);
        CloseHandle(file);
        of_file("file.a", NAMES[i], NULL);
    }
    of_file("file.w", NULL, WIDE);
    of_file("file.missing.a", "none", NULL);
    of_file("file.missing.w", NULL, MISSING);
    of_file("file.directory", ".", NULL);
    of_file("file.nameless", "", NULL);
    line("file.null.a", (DWORD)D3DXGetImageInfoFromFileA(NULL, NULL));
    line("file.null.w", (DWORD)D3DXGetImageInfoFromFileW(NULL, NULL));
    line("file.no_info", (DWORD)D3DXGetImageInfoFromFileA(NAMES[0], NULL));
    line("file.no_info_junk", (DWORD)D3DXGetImageInfoFromFileA(NAMES[1], NULL));
    line("file.no_info_missing", (DWORD)D3DXGetImageInfoFromFileA("none", NULL));
    for (i = 0; i < 3; i++) {
        DeleteFileA(NAMES[i]);
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dximage: start\r\n");
    for (i = 0; i < sizeof IMAGES / sizeof IMAGES[0]; i++) {
        const struct image *image = &IMAGES[i];
        probe(image->name, image->bytes, image->size);
        if (same(image->name, "jpg_rgb")) {
            /* 基準の JPEG は走査の見出しの終わりの 3 バイト手前から読める。 */
            probe(image->name, image->bytes, 620);
            probe(image->name, image->bytes, 619);
        } else if (same(image->name, "jpg_gray")) {
            probe(image->name, image->bytes, 325);
            probe(image->name, image->bytes, 324);
        } else if (same(image->name, "jpg_prog")) {
            probe(image->name, image->bytes, image->size - 1);
        } else if (!same(image->name, "jpg_cmyk") && !same(image->name, "ppm6_cm") &&
            !same(image->name, "ppm_comment_in")) {
            cuts(image);
        }
    }
    files();
    probe("null", NULL, 100);
    probe("empty", IMAGES[0].bytes, 0);
    no_info("no_info", IMAGES[0].bytes, IMAGES[0].size);
    no_info("no_info_junk", "junk", 4);
    no_info("no_info_null", NULL, 4);
    no_info("no_info_empty", "junk", 0);
    put("d3dximage: end\r\n");
    ExitProcess(42);
}
