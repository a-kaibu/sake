// 組の枠 (`NSBox`) と巻き取る枠 (`NSScrollView`)。作ったときの持ち物と画面の木の順は、macOS の記録
// (kikizake `mac/objc/golden/appkit-boxes.stdout`)。SDK のヘッダは使わず、使う形を自分で宣言する。
typedef struct {
    double x, y, width, height;
} NSRect;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
- (void)setTitle:(NSString *)title;
@end
@interface NSBox : NSView
- (NSString *)title;
- (void)setTitle:(NSString *)title;
@end
@interface NSScrollView : NSView
- (NSUInteger)borderType;
- (void)setBorderType:(NSUInteger)type;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)mask backing:(NSUInteger)backing defer:(BOOL)flag;
- (NSView *)contentView;
- (void)setIsVisible:(BOOL)flag;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)run;
@end

int printf(const char *, ...);
int fflush(void *);

static NSButton *button(NSString *title) {
    NSButton *made = [[NSButton alloc] initWithFrame:(NSRect){10, 10, 100, 25}];
    [made setTitle:title];
    return made;
}

int main(void) {
    NSApplication *application = [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 640, 480} styleMask:15 backing:2 defer:0];
    NSBox *box = [[NSBox alloc] initWithFrame:(NSRect){10, 10, 305, 460}];
    printf("box made: title [%s]\n", [[box title] UTF8String]);
    [box setTitle:@"GroupBox 1"];
    [box addSubview:button(@"In box")];
    printf("box titled: title [%s]\n", [[box title] UTF8String]);
    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:(NSRect){325, 10, 305, 460}];
    printf("scroll made: border %lu\n", [scroll borderType]);
    [scroll setBorderType:1];
    printf("scroll lined: border %lu\n", [scroll borderType]);
    [scroll setBorderType:3];
    printf("scroll grooved: border %lu\n", [scroll borderType]);
    [scroll addSubview:button(@"In panel")];
    [[window contentView] addSubview:box];
    [[window contentView] addSubview:scroll];
    [window setIsVisible:1];
    fflush(0);
    [application run];
    return 0;
}
