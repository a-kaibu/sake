/*
 * 画面の大きさを 1280x720 に替えた後の値の縦断シナリオ (user32 の ChangeDisplaySettingsA)。
 * 体験版 2199 (AnimeGameSystem) は画面に収まる最も大きい 16:9 の大きさで全画面にするので、横に長い画面で動かす。
 * 書く値と順は guest/screenvals.h。
 */
#define SCREEN_GUEST "screenhd"
#define SCREEN_AFTER "wide"
#define SCREEN_WIDTH 1280
#define SCREEN_HEIGHT 720
#include "screenvals.h"
