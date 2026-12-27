// 相手の無い動作を、エージェントの操作で応答の連なりに送る。窓が受ける `moved:`、アプリのデリゲートが受ける `pressed:`、
// どれも受けない `ignored:`。順は macOS の記録 (`golden/appkit-chain.stdout`)。SDK のヘッダは使わず、使う形を自分で宣言する。
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSView, NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
@end
@interface NSControl : NSView
- (void)setAction:(SEL)action;
@end
@interface NSButton : NSControl
- (void)setTitle:(NSString *)title;
@end
@interface NSSlider : NSControl
- (double)doubleValue;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)mask backing:(NSUInteger)backing defer:(BOOL)flag;
- (NSView *)contentView;
- (void)setIsVisible:(BOOL)flag;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)setDelegate:(id)delegate;
- (void)run;
@end

int printf(const char *, ...);
int fflush(void *);

@interface Window : NSWindow
@end
@implementation Window
- (void)moved:(NSSlider *)sender {
    printf("window: moved to %g\n", [sender doubleValue]);
    fflush(0);
}
@end

@interface Delegate : NSObject
@end
@implementation Delegate
- (void)pressed:(id)sender {
    printf("delegate: pressed\n");
    fflush(0);
}
@end

int main(void) {
    NSApplication *application = [NSApplication sharedApplication];
    Window *window = [[Window alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    NSSlider *slider = [[NSSlider alloc] initWithFrame:(NSRect){10, 50, 200, 20}];
    [slider setAction:@selector(moved:)];
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){10, 10, 100, 25}];
    [button setTitle:@"Press"];
    [button setAction:@selector(pressed:)];
    NSButton *lonely = [[NSButton alloc] initWithFrame:(NSRect){10, 90, 100, 25}];
    [lonely setTitle:@"Lonely"];
    [lonely setAction:@selector(ignored:)];
    [[window contentView] addSubview:slider];
    [[window contentView] addSubview:button];
    [[window contentView] addSubview:lonely];
    [application setDelegate:[[Delegate alloc] init]];
    [window setIsVisible:1];
    [application run];
    return 0;
}
