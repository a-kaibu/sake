/*
 * 画面の情報の DC を名前で作る縦断シナリオ (gdi32 の CreateICA)。体験版 b502b06fe9f1 (QLIE) は CreateICA("Display") で画面の色の深さを
 * 問う。手順は CreateDCA のゲスト (createdc.c) と同じだが、消した後の GetObjectType は Windows 実機で
 * 10 回に 1 回ほど 0 になるので書かない。
 */
#define MAKE CreateICA
#define STALE 0
#include "createdc.c"
