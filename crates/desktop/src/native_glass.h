#ifndef LINXTERM_NATIVE_GLASS_H
#define LINXTERM_NATIVE_GLASS_H
// What a see-through menu or dialog shows over a desktop or browser, which on Windows is a window of its own lying
// over LinXTerm. LinXTerm draws the menu underneath, in a hole cut for it, so nothing of that window is
// behind it. A picture of the window is taken before the hole is cut, and LinXTerm draws that there. Windows gives
// no picture of what lies under a hole: a part keeps what it showed last until it is uncovered again.
// Windows takes tens of milliseconds over a picture, and waits for the program whose window it is. So it is taken beside
// LinXTerm's own thread, which never waits for it, and already as the pointer comes over LinXTerm's own part of the
// window: a menu opened there then shows at once.
#include <QHash>
#include <QImage>
#include <QPainter>
#include <QQmlApplicationEngine>
#include <QQuickImageProvider>
#include <QString>
#include <algorithm>
#include <atomic>
#include <memory>
#include <system_error>
#include <thread>
#include "window_tools.h"

namespace linxterm_glass {
// One picture on its way. Only `done` tells when the rest of it may be read.
struct Shot {std::atomic<bool> done{false};QImage image;bool blank=true;};
#ifdef Q_OS_WIN
struct Kept {NativeHole hole;qint64 until=0;}; // Until when it was there, 0 while it is.
#endif
struct Picture {
    QImage image;int serial=0;
#ifdef Q_OS_WIN
    qint64 taken=0,told=0; // When it was asked for, and first given to be drawn.
    std::shared_ptr<Shot> coming;qint64 asked=0,since=0;
    QVector<Kept> holes;
#endif
};
inline QHash<QString,Picture>& pictures(){static QHash<QString,Picture> all;return all;}
#ifdef Q_OS_WIN
// What a window of ours and everything in it shows, without its holes.
inline QImage printed(HWND host) {
    RECT all{};GetClientRect(host,&all);
    const int width=all.right,height=all.bottom;
    if(width<=0 || height<=0 || width>7680 || height>4320 || !IsWindowVisible(host))return {};
    const HDC dc=CreateCompatibleDC(nullptr);if(!dc)return {};
    BITMAPINFO info{};info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);info.bmiHeader.biWidth=width;info.bmiHeader.biHeight=-height;
    info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;info.bmiHeader.biCompression=BI_RGB;
    void* pixels=nullptr;const HBITMAP bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&pixels,nullptr,0);
    QImage image;
    if(bitmap) {
        const auto old=SelectObject(dc,bitmap);
        // With 2, PW_RENDERFULLCONTENT, also what the graphics card drew. Never the screen itself.
        if(PrintWindow(host,dc,PW_CLIENTONLY|2)){GdiFlush();image=QImage(static_cast<uchar*>(pixels),width,height,width*4,QImage::Format_RGB32).convertToFormat(QImage::Format_ARGB32_Premultiplied);}
        SelectObject(dc,old);DeleteObject(bitmap);
    }
    DeleteDC(dc);
    return image;
}
// Whether nearly everything of it is one colour, as where Windows gave nothing.
inline bool blank(const QImage& image) {
    const QRgb one=image.isNull()?0:image.pixel(0,0);
    for(int y=0;y<image.height();y+=7)for(int x=0;x<image.width();x+=7)if(image.pixel(x,y)!=one)return false;
    return true;
}
// Nobody waits for this thread: Windows holds it for as long as the window's own program does not answer. So there are never many.
inline std::shared_ptr<Shot> photograph(HWND host) {
    static std::atomic<int> held{0};
    auto shot=std::make_shared<Shot>();
    if(held.load()>=4){shot->done.store(true,std::memory_order_release);return shot;}
    ++held;
    try {std::thread([shot,host]{shot->image=printed(host);shot->blank=blank(shot->image);shot->done.store(true,std::memory_order_release);--held;}).detach();}
    catch(const std::system_error&) {--held;shot->done.store(true,std::memory_order_release);}
    return shot;
}
// Whether the pointer is over LinXTerm's own part of the window in front, from where its menus and dialogs open: 2 while it moves.
inline int reaching(HWND host) {
    static POINT was{};static qint64 moved=0;
    POINT at{};const HWND top=GetAncestor(host,GA_ROOT);
    if(!GetCursorPos(&at) || front_window()!=top)return 0;
    const qint64 now=qint64(GetTickCount64());
    if(at.x!=was.x || at.y!=was.y){was=at;moved=now;}
    const HWND under=WindowFromPoint(at);
    if(!under || GetAncestor(under,GA_ROOT)!=top || under==host || IsChild(host,under))return 0;
    return now-moved<400?2:1;
}
struct Behind {
    int picture=0; // Names the picture to draw, 0 for none.
    int again=0;   // Asks to be asked again after so many milliseconds.
    bool hold=false; // The holes have to wait, or what is behind LinXTerm's drawing shows through for a moment.
};
// Sees to the picture behind holes: `cut` are those there now, `wanted` those to come, and `own` of each are not for something
// open over the window. `glass` is whether the theme has see-through menus while the window shows, and `needed` whether one is
// open. `instead` gives a picture when Windows gives none.
template<class Instead> inline Behind behind(const QString& key,HWND host,const QVector<NativeHole>& cut,int own,const QVector<NativeHole>& wanted,bool glass,bool needed,Instead instead) {
    const int reach=needed?2:glass?reaching(host):0;
    if(!reach){pictures().remove(key);return {};}
    static int serial=0;
    auto& kept=pictures()[key];
    const qint64 now=qint64(GetTickCount64());
    const bool open=cut.size()>own;
    for(auto& was:kept.holes)if(!was.until && !cut.contains(was.hole))was.until=now;
    for(const auto& hole:cut)if(std::none_of(kept.holes.cbegin(),kept.holes.cend(),[&](const Kept& was){return !was.until && was.hole==hole;}))kept.holes.append({hole,0});
    kept.holes.erase(std::remove_if(kept.holes.begin(),kept.holes.end(),[now](const Kept& was){return was.until && was.until<now-3000;}),kept.holes.end());
    if(kept.coming && kept.coming->done.load(std::memory_order_acquire)) {
        const auto shot=std::move(kept.coming);kept.coming.reset();
        QImage fresh=std::move(shot->image);
        if(shot->blank && !open) {
            const QImage other=instead();RECT all{};GetClientRect(host,&all);
            if(!other.isNull())fresh=other.scaled(all.right,all.bottom,Qt::IgnoreAspectRatio,Qt::SmoothTransformation).convertToFormat(QImage::Format_ARGB32_Premultiplied);
        }
        if(!fresh.isNull()) {
            // Where a hole was while it was taken, it shows LinXTerm: there the last picture stays.
            const QImage before=kept.image.isNull() || kept.image.size()==fresh.size()?kept.image:kept.image.scaled(fresh.size());
            QPainter paint(&fresh);paint.setCompositionMode(QPainter::CompositionMode_Source);
            for(const auto& was:std::as_const(kept.holes))if(!was.until || was.until>=kept.asked-50) {
                const QRect place=was.hole.place&fresh.rect();
                if(!before.isNull())paint.drawImage(place,before,place);
                else paint.fillRect(place,Qt::transparent);
            }
            paint.end();
            kept.image=std::move(fresh);kept.serial=++serial;kept.taken=kept.asked;kept.told=0;
        }
    }
    RECT all{};GetClientRect(host,&all);
    const bool none=kept.image.isNull() || kept.image.size()!=QSize(all.right,all.bottom);
    const qint64 age=now-kept.taken;
    // Old enough that a menu opening now should not show it.
    const bool stale=none || !open && age>3000;
    if((stale && (needed || reach==2) || !stale && (open?cut!=wanted:reach==2) && age>1000) && !kept.coming && now-kept.asked>400){kept.coming=photograph(host);kept.asked=now;}
    Behind told;
    if(!kept.image.isNull()){told.picture=kept.serial;if(!kept.told)kept.told=now;}
    if(!needed || open || cut==wanted){kept.since=0;return told;}
    // A menu never waits long for its picture, whatever the other program does.
    if(!kept.since)kept.since=now;
    if(now-kept.since<400) {
        if(stale && kept.coming){told.hold=true;told.again=8;}
        else if(told.picture && now-kept.told<32){told.hold=true;told.again=int(34-(now-kept.told));}
    }
    return told;
}
#endif
class Images final:public QQuickImageProvider {
public:
    Images():QQuickImageProvider(QQuickImageProvider::Image) {}
    // The serial after the slash only makes each new picture a new address.
    QImage requestImage(const QString& id,QSize* size,const QSize&) override {
        const QImage image=pictures().value(id.section(QLatin1Char('/'),0,-2)).image;
        if(size)*size=image.size();
        return image;
    }
};
}
inline void initialize_glass_images(QQmlApplicationEngine& engine) {
    engine.addImageProvider(QStringLiteral("glass"),new linxterm_glass::Images());
}
#endif
