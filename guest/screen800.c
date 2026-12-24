/*
 * 画面の大きさを 800x600 に替えた後の値の縦断シナリオ (user32 の ChangeDisplaySettingsA)。
 * 体験版 4025deebff58 (看護戦隊ナースレンジャー) は始めに 800x600 の全画面にする。
 * 書く値と順は guest/screenvals.h。
 */
#define SCREEN_GUEST "screen800"
#define SCREEN_AFTER "small"
#define SCREEN_WIDTH 800
#define SCREEN_HEIGHT 600
#include "screenvals.h"
