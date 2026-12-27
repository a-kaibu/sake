// 画像の欄、名前の色と層、下に見出しを置いたタブ。値は macOS の記録 (kikizake `mac/objc/golden/appkit-layers.stdout`)。
// SDK のヘッダは使わず、使う形を自分で宣言する。
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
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
@interface NSColor : NSObject
+ (NSColor *)redColor;
+ (NSColor *)yellowColor;
- (const void *)CGColor;
@end
@interface CALayer : NSObject
- (void)setBackgroundColor:(const void *)color;
- (const void *)backgroundColor;
@end
@interface NSView (Layer)
- (void)setWantsLayer:(BOOL)wants;
- (BOOL)wantsLayer;
- (CALayer *)layer;
@end
@interface NSImage : NSObject
+ (NSImage *)imageNamed:(NSString *)name;
@end
@interface NSImageView : NSView
- (NSImage *)image;
- (void)setImage:(NSImage *)image;
- (NSUInteger)imageFrameStyle;
- (void)setImageFrameStyle:(NSUInteger)style;
@end
@interface NSTabViewItem : NSObject
- (void)setLabel:(NSString *)label;
- (NSView *)view;
@end
@interface NSTabView : NSView
- (void)insertTabViewItem:(NSTabViewItem *)item atIndex:(NSInteger)index;
- (NSUInteger)tabViewType;
- (NSUInteger)tabPosition;
- (void)setTabPosition:(NSUInteger)position;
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

int main(void) {
    [NSApplication sharedApplication];
    NSImage *missing = [NSImage imageNamed:@"Logo.png"];
    printf("image named: %d\n", missing != 0);
    NSImageView *picture = [[NSImageView alloc] initWithFrame:(NSRect){10, 10, 280, 280}];
    printf("picture made: image %d style %lu\n", [picture image] != 0, [picture imageFrameStyle]);
    [picture setImage:missing];
    [picture setImageFrameStyle:2];
    printf("picture set: image %d style %lu\n", [picture image] != 0, [picture imageFrameStyle]);
    NSTabViewItem *item = [[NSTabViewItem alloc] init];
    [item setLabel:@"Red"];
    NSView *page = [item view];
    printf("page: wants %d layer %d\n", [page wantsLayer], [page layer] != 0);
    [page setWantsLayer:1];
    printf("page layered: wants %d layer %d\n", [page wantsLayer], [page layer] != 0);
    printf("colours: red %d yellow %d same %d\n", [[NSColor redColor] CGColor] != 0, [[NSColor yellowColor] CGColor] != 0, [NSColor redColor] == [NSColor redColor]);
    [[page layer] setBackgroundColor:[[NSColor redColor] CGColor]];
    printf("background: %d\n", [[page layer] backgroundColor] != 0);
    NSTabView *tabs = [[NSTabView alloc] initWithFrame:(NSRect){10, 10, 370, 250}];
    printf("tabs: position %lu type %lu\n", [tabs tabPosition], [tabs tabViewType]);
    [tabs setTabPosition:2];
    printf("tabs at the bottom: position %lu type %lu\n", [tabs tabPosition], [tabs tabViewType]);
    [tabs insertTabViewItem:item atIndex:0];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 390, 270} styleMask:15 backing:2 defer:0];
    [[window contentView] addSubview:tabs];
    [[window contentView] addSubview:picture];
    [window setIsVisible:1];
    printf("page shown: wants %d layer %d background %d\n", [page wantsLayer], [page layer] != 0, [[page layer] backgroundColor] != 0);
    fflush(0);
    [[NSApplication sharedApplication] run];
    return 0;
}
