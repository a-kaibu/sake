// `NSAlert` を窓のシートにして、エージェントがシートのボタンを押す。裏の窓のボタンは押せない。動きは macOS の記録
// (kikizake `mac/objc/golden/appkit-alert.stdout`)。SDK のヘッダは使わず、使う形を自分で宣言する。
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
- (void)setTarget:(id)target;
@end
@interface NSButton : NSControl
- (void)setTitle:(NSString *)title;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)mask backing:(NSUInteger)backing defer:(BOOL)flag;
- (NSView *)contentView;
- (void)setIsVisible:(BOOL)flag;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSAlert : NSObject
- (void)setMessageText:(NSString *)text;
- (NSString *)messageText;
- (void)setInformativeText:(NSString *)text;
- (NSString *)informativeText;
- (void)setAlertStyle:(NSUInteger)style;
- (NSUInteger)alertStyle;
- (NSButton *)addButtonWithTitle:(NSString *)title;
- (void)beginSheetModalForWindow:(NSWindow *)window completionHandler:(void (^)(NSInteger))handler;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
@end

int printf(const char *, ...);
int fflush(void *);

@interface Target : NSObject
@property(unsafe_unretained) NSWindow *window;
@end
@implementation Target
- (void)ask:(id)sender {
    NSAlert *alert = [[NSAlert alloc] init];
    [alert setMessageText:@"Message"];
    [alert setInformativeText:@"Hello, World!"];
    [alert setAlertStyle:2];
    [alert addButtonWithTitle:@"OK"];
    [alert addButtonWithTitle:@"Cancel"];
    printf("alert [%s] [%s] style %lu\n", [[alert messageText] UTF8String], [[alert informativeText] UTF8String], [alert alertStyle]);
    [alert beginSheetModalForWindow:self.window completionHandler:^(NSInteger code) {
        printf("answered %ld\n", code);
        fflush(0);
    }];
    printf("shown\n");
    fflush(0);
}
- (void)plain:(id)sender {
    NSAlert *alert = [[NSAlert alloc] init];
    [alert setMessageText:@"Plain"];
    [alert beginSheetModalForWindow:self.window completionHandler:^(NSInteger code) {
        printf("answered %ld\n", code);
        fflush(0);
    }];
}
- (void)silent:(id)sender {
    NSAlert *alert = [[NSAlert alloc] init];
    [alert beginSheetModalForWindow:self.window completionHandler:(void (^)(NSInteger))0];
}
@end

static void add(NSWindow *window, id target, double y, NSString *title, SEL action) {
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){10, y, 150, 25}];
    [button setTitle:title];
    [button setTarget:target];
    [button setAction:action];
    [[window contentView] addSubview:button];
}

int main(void) {
    NSApplication *application = [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    Target *target = [[Target alloc] init];
    target.window = window;
    add(window, target, 10, @"Ask", @selector(ask:));
    add(window, target, 40, @"Ask plain", @selector(plain:));
    add(window, target, 70, @"Ask silently", @selector(silent:));
    [window setIsVisible:1];
    [application run];
    return 0;
}
