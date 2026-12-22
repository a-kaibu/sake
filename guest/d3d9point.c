/*
 * Direct3D 9 のテクスチャ座標の補間の端数 (d3d9): 2 の冪でない大きさの絵の線形の標本と、2 の冪の大きさの絵の点の標本。
 */
#include "d3d9coord.h"

void entry(void) {
    void *big, *odd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9point: start\r\n");
    open_device(CX, CY);
    big = ramp(2048, 1024);
    odd = ramp(1280, 720);
    render_state(0x16, 1);
    sampler_state(5, 2);
    sampler_state(6, 2);
    show("odd", odd, 0, 0, 1024, 576, 0.5f / 1280, 0.5f / 720, 1024.5f / 1280, 576.5f / 720);
    show("odd.sprite", odd, 99.5f, 49.5f, 419.5f, 289.5f, 37.0f / 1280, 11.0f / 720, 357.0f / 1280, 251.0f / 720);
    sampler_state(5, 1);
    sampler_state(6, 1);
    show("point.trial", big, 0, 0, 1024, 576, 0.000244140625f, 0.00048828125f, 0.6253662109375f, 0.703857421875f);
    show("point.same", big, 0, 0, 1024, 576, 0, 0, 0.5f, 0.5625f);
    show("point.half", big, -0.5f, -0.5f, 1023.5f, 575.5f, 0, 0, 0.5f, 0.5625f);
    SLOT(CALL2, dev, DEVICE9_SET_TEXTURE)(dev, 0, 0);
    SLOT(CALL0, big, D3D9_RELEASE)(big);
    SLOT(CALL0, odd, D3D9_RELEASE)(odd);
    close_device();
    put("d3d9point: end\r\n");
    ExitProcess(42);
}
