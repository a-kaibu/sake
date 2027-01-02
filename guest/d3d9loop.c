/*
 * 性能の契約の Direct3D 9 のゲスト (d3d9loop): frames.txt に書いた数の画面を、消して、三角形ストリップを一つ描いて、
 * 見せる。1 画面あたりの確保の回数を、画面の数だけ違う二つの実行の差で測る (contracts/allocs.rs)。
 */
#include "d3d9trial.h"
#include "frames.h"

void entry(void) {
    DWORD i, count = frames();
    open_trial();
    for (i = 0; i < count; i++) {
        SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0xff000000u, 0x3F800000u, 0);
        SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
        SLOT(CALL1, dev, DEVICE9_SET_FVF)(dev, TRIAL_FVF);
        quad(10, 10, 64, 64, 64, 0xffff0000u, 0);
        SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
        SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0);
    }
    ExitProcess(42);
}
