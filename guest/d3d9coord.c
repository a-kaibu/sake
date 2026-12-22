/*
 * Direct3D 9 のテクスチャ座標の補間の端数 (d3d9): 2 の冪の大きさの絵の線形の標本。
 */
#include "d3d9coord.h"

void entry(void) {
    void *big;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9coord: start\r\n");
    open_device(CX, CY);
    big = ramp(2048, 1024);
    render_state(0x16, 1);
    sampler_state(5, 2);
    sampler_state(6, 2);
    show("trial", big, 0, 0, 1024, 576, 0.000244140625f, 0.00048828125f, 0.6253662109375f, 0.703857421875f);
    show("full", big, -0.5f, -0.5f, 1023.5f, 575.5f, 0, 0, 0.625f, 0.703125f);
    show("part", big, 10, 20, 810, 470, 0, 0, 1, 1);
    show("same", big, 0, 0, 1024, 576, 0.000244140625f, 0.00048828125f, 0.500244140625f, 0.56298828125f);
    show("sprite", big, 100, 50, 420, 290, 37.5f / 2048, 11.5f / 1024, 357.5f / 2048, 251.5f / 1024);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    SLOT(CALL0, big, D3D9_RELEASE)(big);
    close_device();
    put("d3d9coord: end\r\n");
    ExitProcess(42);
}
