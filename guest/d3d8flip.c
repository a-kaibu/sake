/* 並びを入れ替える出し方と、矩形や大きさの違う窓への Present を測る Direct3D 8 のゲスト。 */
#include "d3d8dev.h"

typedef void *HDC;
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT DWORD WINAPI GetPixel(HDC dc, int x, int y);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI FindWindowA(const char *class_name, const char *name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

static HWND window;

static void *back_of(DWORD index) {
    void *back = NULL;
    SLOT(CALL3, dev, DEVICE8_GET_BACK_BUFFER)(dev, index, 0, (DWORD)&back);
    return back;
}

/* 左上・右上・左下・右下を `color` から違う色で塗る。画素を一つずつ書くと性質試験で繰り返すには命令が多いので、描く先にして Clear で塗る。 */
static void fill(void *surface, DWORD color) {
    void *bound = NULL;
    DWORD form[8];
    DWORD quarter;
    SLOT(CALL1, surface, SURFACE8_GET_DESC)(surface, (DWORD)form);
    call1(DEVICE8_GET_RENDER_TARGET, (DWORD)&bound);
    if (call2(DEVICE8_SET_RENDER_TARGET, (DWORD)surface, 0) != 0) {
        line("unfilled", color);
    }
    for (quarter = 0; quarter < 4; quarter++) {
        DWORD right = quarter & 1;
        DWORD low = quarter >> 1;
        DWORD rect[4];
        rect[0] = right * (form[6] / 2);
        rect[1] = low * (form[7] / 2);
        rect[2] = rect[0] + form[6] / 2;
        rect[3] = rect[1] + form[7] / 2;
        SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 1, (DWORD)rect, 1, color + right * 0x00400000u + low * 0x00004000u, 0, 0);
    }
    call2(DEVICE8_SET_RENDER_TARGET, (DWORD)bound, 0);
    SLOT(CALL0, bound, SURFACE8_RELEASE)(bound);
}

static DWORD first_pixel(void *surface) {
    DWORD locked[2] = {0, 0};
    DWORD value;
    if (SLOT(CALL3, surface, SURFACE8_LOCK_RECT)(surface, (DWORD)locked, 0, 0x10) != 0) {
        return 0xDEADu;
    }
    value = *(const DWORD *)locked[1];
    SLOT(CALL0, surface, SURFACE8_UNLOCK_RECT)(surface);
    return value;
}

/* 窓のクライアント領域の、決まった点の色。 */
static void looked(const char *name, DWORD number) {
    static const int points[][2] = {{0, 0}, {79, 59}, {80, 60}, {159, 119}, {160, 120}, {161, 121}, {239, 179}, {318, 238}, {319, 239}, {321, 241}, {479, 359}, {639, 479}};
    DWORD got[12];
    DWORD i;
    HDC dc;
    Sleep(200);
    dc = GetDC(window);
    for (i = 0; i < 12; i++) {
        got[i] = GetPixel(dc, points[i][0], points[i][1]);
    }
    ReleaseDC(window, dc);
    d3d_words(name, number, got, 12);
}

static DWORD present(const RECT *source, const RECT *target_rect, const void *region) {
    return SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, (DWORD)source, (DWORD)target_rect, 0, (DWORD)region);
}

static DWORD reset(DWORD count, DWORD swap) {
    DWORD words[PRESENT8_WORDS];
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = count;
    words[5] = swap;
    words[6] = (DWORD)window;
    words[7] = 1;
    words[10] = 1;
    return call1(DEVICE8_RESET, (DWORD)words);
}

static void rotated(DWORD count) {
    void *backs[3];
    DWORD got[6];
    DWORD i, round;
    line("flip", count);
    line(" reset", reset(count, 2));
    for (i = 0; i < count; i++) {
        backs[i] = back_of(i);
        fill(backs[i], 0xFF000010u * 1 + i * 0x20u);
    }
    for (round = 0; round < count + 2; round++) {
        line(" present", present(NULL, NULL, NULL));
        for (i = 0; i < count; i++) {
            void *back = back_of(i);
            got[i] = back == backs[i];
            got[3 + i] = first_pixel(back);
            SLOT(CALL0, back, SURFACE8_RELEASE)(back);
        }
        for (i = count; i < 3; i++) {
            got[i] = got[3 + i] = 0;
        }
        d3d_words("  after", round, got, 6);
        looked("  window", round);
    }
    {
        static const RECT part = {0, 0, 16, 16};
        void *current = NULL;
        line(" rect", present(&part, NULL, NULL));
        call1(DEVICE8_GET_RENDER_TARGET, (DWORD)&current);
        line(" bound", current == backs[0]);
        if (current != NULL) {
            SLOT(CALL0, current, SURFACE8_RELEASE)(current);
        }
    }
    for (i = 0; i < count; i++) {
        SLOT(CALL0, backs[i], SURFACE8_RELEASE)(backs[i]);
    }
}

static void copied(DWORD swap) {
    static const RECT quarter = {0, 0, 160, 120};
    static const RECT middle = {80, 60, 240, 180};
    static const RECT outside = {160, 120, 480, 360};
    static const RECT negative = {-40, -30, 120, 90};
    static const RECT empty = {10, 10, 10, 10};
    static const RECT inverted = {100, 100, 20, 20};
    static const RECT *const sources[] = {NULL, &quarter, NULL, &middle, &outside, NULL, &negative, &empty, &inverted, NULL, NULL};
    static const RECT *const targets[] = {NULL, NULL, &quarter, &quarter, NULL, &outside, NULL, NULL, NULL, &empty, &inverted};
    void *back;
    DWORD i;
    line("copy", swap);
    line(" reset", reset(1, swap));
    back = back_of(0);
    for (i = 0; i < sizeof sources / sizeof sources[0]; i++) {
        fill(back, 0xFF101010u);
        line(" clear", present(NULL, NULL, NULL));
        fill(back, 0xFF000080u + i);
        line(" present", present(sources[i], targets[i], NULL));
        line(" kept", first_pixel(back));
        looked(" window", i);
    }
    {
        /* RGNDATA: 見出し 8 語と矩形 2 つ。 */
        static const DWORD region[] = {32, 1, 2, 32, 0, 0, 200, 150, 0, 0, 40, 30, 120, 90, 200, 150};
        fill(back, 0xFF101010u);
        present(NULL, NULL, NULL);
        fill(back, 0xFF0000F0u);
        line(" region", present(NULL, NULL, region));
        looked(" window", 100);
    }
    SetWindowPos(window, NULL, 0, 0, 656, 519, 0x16);
    fill(back, 0xFF000020u);
    line(" larger", present(NULL, NULL, NULL));
    looked(" window", 200);
    SetWindowPos(window, NULL, 0, 0, 176, 159, 0x16);
    fill(back, 0xFF000060u);
    line(" smaller", present(NULL, NULL, NULL));
    looked(" window", 201);
    SetWindowPos(window, NULL, 0, 0, 336, 279, 0x16);
    SLOT(CALL0, back, SURFACE8_RELEASE)(back);
}

static DWORD reset_plain(DWORD swap) {
    DWORD words[PRESENT8_WORDS];
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = swap;
    words[6] = (DWORD)window;
    words[7] = 1;
    return call1(DEVICE8_RESET, (DWORD)words);
}

/* Lock できない裏の面での矩形と領域。 */
static void unlocked(DWORD swap) {
    static const RECT part = {0, 0, 100, 100};
    static const DWORD region[] = {32, 1, 1, 16, 0, 0, 100, 100, 0, 0, 100, 100};
    line("plain", swap);
    line(" reset", reset_plain(swap));
    line(" source", present(&part, NULL, NULL));
    line(" target", present(NULL, &part, NULL));
    line(" region", present(NULL, NULL, region));
    line(" whole", present(NULL, NULL, NULL));
}

/* 裏の面を画素ごとに違う色にする。色は一度だけ画像の面に作り、CopyRects で写す。 */
static void noise(void *surface) {
    static void *image;
    DWORD locked[2] = {0, 0};
    DWORD x, y;
    if (image == NULL) {
        seed = 0x2545F491u;
        SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 320, 240, D3DFMT_X8R8G8B8, (DWORD)&image);
        SLOT(CALL3, image, SURFACE8_LOCK_RECT)(image, (DWORD)locked, 0, 0);
        for (y = 0; y < 240; y++) {
            DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
            for (x = 0; x < 320; x++) {
                row[x] = 0xFF000000u | (word() >> 8);
            }
        }
        SLOT(CALL0, image, SURFACE8_UNLOCK_RECT)(image);
    }
    if (SLOT(CALL5, dev, DEVICE8_COPY_RECTS)(dev, (DWORD)image, 0, 0, (DWORD)surface, 0) != 0) {
        line("unfilled", 1);
    }
}

/* 窓の `top` の行の左から 48 画素と、`left` の列の上から 48 画素と、全体の 7 画素おきの要約。 */
static void sampled(const char *name, int left, int top, int width, int height) {
    DWORD got[48];
    DWORD hash = FNV_BASIS;
    int i, x, y;
    HDC dc;
    Sleep(200);
    dc = GetDC(window);
    for (i = 0; i < 48; i++) {
        got[i] = GetPixel(dc, left + i, top);
    }
    d3d_words(name, 0, got, 48);
    for (i = 0; i < 48; i++) {
        got[i] = GetPixel(dc, left, top + i);
    }
    d3d_words(name, 1, got, 48);
    for (y = top; y < top + height; y += 7) {
        for (x = left; x < left + width; x += 7) {
            DWORD value = GetPixel(dc, x, y);
            hash = digest(hash, &value, 1);
        }
    }
    line(name, hash);
    ReleaseDC(window, dc);
}

/* 伸ばすときの補間。窓のクライアント領域は 500x300。 */
static void stretched(void) {
    static const RECT odd = {10, 10, 73, 57};
    static const RECT big = {0, 0, 200, 150};
    static const RECT offset = {5, 7, 105, 107};
    static const RECT same = {0, 0, 100, 100};
    static const RECT thin = {100, 100, 103, 102};
    static const RECT less = {0, 0, 37, 29};
    void *back;
    line("stretch", 3);
    line(" reset", reset(1, 3));
    back = back_of(0);
    SetWindowPos(window, NULL, 0, 0, 516, 339, 0x16);
    noise(back);
    line(" whole", present(NULL, NULL, NULL));
    sampled(" at", 0, 0, 500, 300);
    sampled(" inner", 201, 101, 100, 100);
    line(" odd", present(&odd, &big, NULL));
    sampled(" at", 0, 0, 200, 150);
    line(" copied", present(&offset, &same, NULL));
    sampled(" at", 0, 0, 100, 100);
    line(" thin", present(&thin, &big, NULL));
    sampled(" at", 0, 0, 200, 150);
    line(" shrunk", present(NULL, &less, NULL));
    sampled(" at", 0, 0, 37, 29);
    SetWindowPos(window, NULL, 0, 0, 336, 279, 0x16);
    SLOT(CALL0, back, SURFACE8_RELEASE)(back);
}

/* はみ出る矩形を奇数の比で伸ばすとき、どの画素まで書いてどの画素を読むか。 */
static void clipped(void) {
    static const RECT low = {-33, -17, 101, 59};
    static const RECT high = {287, 201, 351, 249};
    static const RECT big = {0, 0, 200, 150};
    static const RECT out = {211, 157, 407, 301};
    static const RECT before = {-23, -31, 154, 102};
    static const RECT odd = {13, 11, 50, 40};
    static const RECT *const sources[] = {&low, &high, NULL, NULL, &odd, &low, &high};
    static const RECT *const targets[] = {&big, &big, &out, &before, &out, &out, &before};
    void *back;
    DWORD i;
    line("clipped", 3);
    line(" reset", reset(1, 3));
    back = back_of(0);
    for (i = 0; i < sizeof sources / sizeof sources[0]; i++) {
        fill(back, 0xFF101010u);
        present(NULL, NULL, NULL);
        noise(back);
        line(" case", present(sources[i], targets[i], NULL));
        sampled(" edge", 30, 20, 100, 80);
        sampled(" edge", 180, 140, 60, 60);
        sampled(" edge", 130, 80, 60, 40);
    }
    SLOT(CALL0, back, SURFACE8_RELEASE)(back);
}

/* 別の隠れたウィンドウに作ったばかりの装置の DISCARD の矩形。 */
static void fresh(void) {
    static const RECT part = {0, 0, 100, 100};
    DWORD words[PRESENT8_WORDS];
    void *d3d = Direct3DCreate8(220);
    void *old = dev;
    HWND other = CreateWindowExA(0, "SakeFlip", "SakeFresh", 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, GetModuleHandleA(NULL), NULL);
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)other;
    words[7] = 1;
    dev = NULL;
    line("fresh", 0);
    line(" create", SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)other, 0x20, (DWORD)words, (DWORD)&dev));
    line(" source", present(&part, NULL, NULL));
    line(" whole", present(NULL, NULL, NULL));
    line(" after", present(&part, NULL, NULL));
    line(" reset", call1(DEVICE8_RESET, (DWORD)words));
    line(" again", present(&part, NULL, NULL));
    SLOT(CALL0, dev, DEVICE8_RELEASE)(dev);
    dev = old;
}

/* 全部はみ出る矩形、両方がはみ出る矩形と、裏の面の数と出し方ごとの矩形。 */
static void edges(void) {
    static const RECT right = {400, 0, 500, 100};
    static const RECT below_all = {0, 300, 100, 400};
    static const RECT touching = {-50, -50, 0, 0};
    static const RECT sliver = {-1000, 0, 1, 240};
    static const RECT from = {-37, -29, 251, 199};
    static const RECT to = {-19, -41, 300, 260};
    static const RECT wide = {-91, -13, 391, 271};
    static const RECT part = {0, 0, 100, 100};
    static const RECT *const sources[] = {&right, NULL, &below_all, NULL, &touching, &sliver, &from, &wide, NULL};
    static const RECT *const targets[] = {NULL, &right, NULL, &below_all, NULL, NULL, &to, &from, &sliver};
    static const DWORD forms[][2] = {{2, 1}, {3, 1}, {1, 4}, {2, 3}};
    void *back;
    DWORD i;
    line("edges", 3);
    line(" reset", reset(1, 3));
    back = back_of(0);
    for (i = 0; i < sizeof sources / sizeof sources[0]; i++) {
        fill(back, 0xFF101010u);
        present(NULL, NULL, NULL);
        noise(back);
        line(" case", present(sources[i], targets[i], NULL));
        sampled(" edge", 0, 0, 320, 240);
        sampled(" edge", 250, 180, 60, 60);
    }
    SLOT(CALL0, back, SURFACE8_RELEASE)(back);
    for (i = 0; i < sizeof forms / sizeof forms[0]; i++) {
        line("form", forms[i][0] * 16 + forms[i][1]);
        line(" reset", reset(forms[i][0], forms[i][1]));
        line(" rect", present(&part, NULL, NULL));
        line(" whole", present(NULL, NULL, NULL));
    }
}

/* 全画面の装置の並びの回り方。裏の面は 2 つ。 */
static void covering(void) {
    static const RECT part = {0, 0, 100, 100};
    DWORD words[PRESENT8_WORDS];
    void *backs[2];
    DWORD got[2];
    DWORD i, round;
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 640;
    words[1] = 480;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 2;
    words[5] = 2;
    words[6] = (DWORD)window;
    words[10] = 1;
    line("covering", call1(DEVICE8_RESET, (DWORD)words));
    for (i = 0; i < 2; i++) {
        backs[i] = back_of(i);
        fill(backs[i], 0xFF000010u + i * 0x20u);
    }
    for (round = 0; round < 4; round++) {
        line(" present", present(NULL, NULL, NULL));
        for (i = 0; i < 2; i++) {
            got[i] = first_pixel(backs[i]);
        }
        d3d_words("  after", round, got, 2);
    }
    line(" rect", present(&part, NULL, NULL));
    for (i = 0; i < 2; i++) {
        SLOT(CALL0, backs[i], SURFACE8_RELEASE)(backs[i]);
    }
    line(" reset", reset(1, 3));
}

void entry(void) {
    DWORD count;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("SakeFlip");
    window = FindWindowA("SakeFlip", "SakeFlip");
    ShowWindow(window, 5);
    UpdateWindow(window);
    for (count = 1; count <= 3; count++) {
        rotated(count);
    }
    copied(1);
    copied(3);
    stretched();
    unlocked(1);
    unlocked(3);
    clipped();
    fresh();
    edges();
    covering();
    put("d3d8flip: end\r\n");
    ExitProcess(42);
}
