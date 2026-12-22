/*
 * guest/bgiwin.c と同じ順に、前面になった後で画面の外のまま大きさを変え (WM_GETMINMAXINFO・WM_NCCALCSIZE・WM_SIZE を見る)、
 * 左端が画面の外へ出る所 (x = -8) へ動かして見せるシナリオ。体験版 47d8 (BGI) が 1024x576 の画面を選んで見せる順。
 */
#define BGI_NAME "bgigrow"
#define BGI_GROW
#define BGI_FRAME_X (-8)
#include "bgiwin.c"
