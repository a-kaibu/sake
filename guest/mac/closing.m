// 窓の「閉じる」をシートで確かめる。答えのブロックはオブジェクトを取り込み、「はい」なら窓を閉じて `stop:` する。
// 取り込んだ物の参照の数、`stop:` の後の `isRunning`、閉じた後の窓は macOS の記録
// (kikizake `mac/objc/golden/appkit-sheetclose.stdout`)。SDK のヘッダは使わず、使う形を自分で宣言する。
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSString, NSView;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
- (NSUInteger)retainCount;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
- (void)setTitle:(NSString *)title;
- (void)setAction:(SEL)action;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (void)setIsVisible:(BOOL)flag;
- (void)performClose:(id)sender;
- (void)close;
- (BOOL)isVisible;
@end
@interface NSAlert : NSObject
- (NSButton *)addButtonWithTitle:(NSString *)title;
- (void)setMessageText:(NSString *)text;
- (void)beginSheetModalForWindow:(NSWindow *)window completionHandler:(void (^)(NSInteger code))handler;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (BOOL)setActivationPolicy:(NSInteger)policy;
- (BOOL)isRunning;
- (void)run;
- (void)stop:(id)sender;
@end

int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

static NSObject *held;

@interface Window : NSWindow
@end
@implementation Window
- (BOOL)windowShouldClose:(id)sender {
    say("should close: visible %d held %lu\n", [self isVisible], [held retainCount]);
    NSAlert *alert = [[NSAlert alloc] init];
    [alert setMessageText:@"Close Window"];
    [alert addButtonWithTitle:@"Yes"];
    [alert addButtonWithTitle:@"No"];
    NSObject *captured = held;
    [alert beginSheetModalForWindow:self completionHandler:^(NSInteger code) {
      say("handler %ld held %lu\n", code, [captured retainCount]);
      if (code == 1000) {
          [sender close];
          say("closed: visible %d\n", [self isVisible]);
          [[NSApplication sharedApplication] stop:sender];
          say("stop returned: running %d\n", [[NSApplication sharedApplication] isRunning]);
      }
    }];
    say("begun: held %lu\n", [held retainCount]);
    return 0;
}
@end

int main(void) {
    NSApplication *app = [NSApplication sharedApplication];
    [app setActivationPolicy:0];
    held = [[NSObject alloc] init];
    Window *window = [[Window alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){20, 20, 100, 32}];
    [button setTitle:@"Close"];
    [button setAction:@selector(performClose:)];
    [[window contentView] addSubview:button];
    [window setIsVisible:1];
    [app run];
    say("run returned: visible %d held %lu\n", [window isVisible], [held retainCount]);
    return 0;
}
