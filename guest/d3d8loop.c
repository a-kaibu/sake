/*
 * 性能の契約の Direct3D 8 のゲスト (d3d8loop): frames.txt に書いた数の画面を、消して、三角形ストリップを一つ描いて、
 * 見せる。1 画面あたりの確保の回数を、画面の数だけ違う二つの実行の差で測る (contracts/allocs.rs)。
 */
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_DIFFUSE。 */
#define LOOP_FVF 0x44u

/* frames.txt の十進の数。 */
static DWORD frames(void) {
    char text[16];
    DWORD read = 0, count = 0, i;
    HANDLE file = CreateFileA("frames.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE || !ReadFile(file, text, sizeof(text), &read, NULL)) {
        ExitProcess(1);
    }
    CloseHandle(file);
    for (i = 0; i < read && text[i] >= '0' && text[i] <= '9'; i++) {
        count = count * 10 + (DWORD)(text[i] - '0');
    }
    return count;
}

void entry(void) {
    /* x、y、z、rhw、色。64×64 の四角。 */
    static DWORD quad[20];
    static const float PLACE[4][2] = {{10, 10}, {74, 10}, {10, 74}, {74, 74}};
    DWORD i, count = frames();
    for (i = 0; i < 4; i++) {
        quad[i * 5] = bits(PLACE[i][0]);
        quad[i * 5 + 1] = bits(PLACE[i][1]);
        quad[i * 5 + 2] = 0;
        quad[i * 5 + 3] = ONE;
        quad[i * 5 + 4] = 0xffff0000u;
    }
    start("SakeD3d8loop");
    call1(DEVICE8_SET_VERTEX_SHADER, LOOP_FVF);
    for (i = 0; i < count; i++) {
        clear(1, 0xff000000u, ONE, 0);
        call0(DEVICE8_BEGIN_SCENE);
        draw_up(5, 2, quad, 20);
        call0(DEVICE8_END_SCENE);
        SLOT(CALL4, dev, DEVICE8_PRESENT)(dev, 0, 0, 0, 0);
    }
    ExitProcess(42);
}
