// タブ (`NSTabView`)。項目の並びと選んでいる項目、画面の木の順は macOS の記録 (kikizake `mac/objc/golden/appkit-boxes.stdout`)。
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
@interface NSButton : NSView
- (void)setTitle:(NSString *)title;
@end
@interface NSTabViewItem : NSObject
- (NSString *)label;
- (void)setLabel:(NSString *)label;
- (NSView *)view;
- (NSUInteger)tabState;
@end
@interface NSTabView : NSView
- (void)insertTabViewItem:(NSTabViewItem *)item atIndex:(NSInteger)index;
- (void)addTabViewItem:(NSTabViewItem *)item;
- (NSInteger)numberOfTabViewItems;
- (NSTabViewItem *)selectedTabViewItem;
- (NSInteger)indexOfTabViewItem:(NSTabViewItem *)item;
- (void)selectTabViewItemAtIndex:(NSInteger)index;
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

static NSTabViewItem *item(NSString *label) {
    NSTabViewItem *made = [[NSTabViewItem alloc] init];
    [made setLabel:label];
    return made;
}

static void tabs(const char *when, NSTabView *view) {
    printf("%s: items %ld selected [%s] index %ld\n", when, [view numberOfTabViewItems], [[[view selectedTabViewItem] label] UTF8String],
           [view indexOfTabViewItem:[view selectedTabViewItem]]);
}

int main(void) {
    NSApplication *application = [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 390, 270} styleMask:15 backing:2 defer:0];
    NSTabView *view = [[NSTabView alloc] initWithFrame:(NSRect){10, 10, 370, 250}];
    NSTabViewItem *first = item(@"tabPage1");
    NSTabViewItem *second = item(@"tabPage2");
    NSTabViewItem *third = item(@"tabPage3");
    [view insertTabViewItem:first atIndex:0];
    tabs("one", view);
    [view addTabViewItem:second];
    [view insertTabViewItem:third atIndex:0];
    tabs("three", view);
    printf("states %lu %lu %lu\n", [first tabState], [second tabState], [third tabState]);
    [[first view] addSubview:button(@"On page 1")];
    [[second view] addSubview:button(@"On page 2")];
    [[window contentView] addSubview:view];
    [window setIsVisible:1];
    [view selectTabViewItemAtIndex:2];
    tabs("selected 2", view);
    [view selectTabViewItemAtIndex:1];
    tabs("selected 1", view);
    fflush(0);
    [application run];
    return 0;
}
