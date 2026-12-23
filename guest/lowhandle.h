/*
 * 最上位のビットの立たないハンドルを作る。
 *
 * 32 ビットのプログラムの画像と色空間のハンドルは、作り直すうちに半分の割合で最上位のビットが立つ。立つハンドルは、DC に
 * 選んであるものを選び直したときの動きが違う (docs/measured/gdi32.md)。答えが回によって変わらないよう、選び直すハンドルはこれで作る。
 */
#ifndef SAKE_GUEST_LOWHANDLE_H
#define SAKE_GUEST_LOWHANDLE_H

#define LOW_HANDLE(made, call) \
    do {                       \
        (made) = (call);       \
    } while ((int)(DWORD)(made) < 0)

#endif
