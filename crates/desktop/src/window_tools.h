#ifndef LINXTERM_WINDOW_TOOLS_H
#define LINXTERM_WINDOW_TOOLS_H
// What the program asks of its own windows: which is in front, what is open over it, and where.
#include <QAccessible>
#include <QColor>
#include <QCursor>
#include <QDateTime>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPair>
#include <QQuickItem>
#include <QQuickWindow>
#include <QRect>
#include <QString>
#include <QtMath>
#include <QVector>
#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif
// Named-window lookup exposes only this application's workspace surfaces.
inline QQuickWindow* linxterm_window_named(const QString& name) {
    if(name != QStringLiteral("LinXTermMainWindow") && !name.startsWith(QStringLiteral("LinXTermDetached-"))) return nullptr;
    for (auto* window : QGuiApplication::topLevelWindows()) {
        if (window->objectName() == name)
            return qobject_cast<QQuickWindow*>(window);
    }
    return nullptr;
}
#ifdef Q_OS_WIN
// The window in front. Windows can name Chrome's, held inside a tab: the one around it counts then.
inline HWND front_window(){return GetAncestor(GetForegroundWindow(),GA_ROOT);}
// A hole in a desktop or Chrome window lying over LinXTerm, where something of LinXTerm's is open over it.
// It is a pixel larger all round, and as round at the corners as what it is for.
struct NativeHole {
    QRect place;int radius=0;
    bool operator==(const NativeHole& other) const {return place==other.place && radius==other.radius;}
    bool operator!=(const NativeHole& other) const {return !(*this==other);}
};
// From LinXTerm's place for it, in the window's units, to the native window's pixels.
inline NativeHole native_hole(const QJsonObject& hole,double scale,int left,int top) {
    return {QRect(qFloor(hole.value("x").toDouble()*scale)-left-1,qFloor(hole.value("y").toDouble()*scale)-top-1,
        qCeil(hole.value("width").toDouble()*scale)+2,qCeil(hole.value("height").toDouble()*scale)+2),
        qMax(0,qRound(hole.value("radius").toDouble()*scale))};
}
// Whether one of them is for a see-through menu or dialog, behind which a picture of the window has to be drawn.
inline bool native_clear(const QJsonObject& asked) {
    if(asked.value("glass").toBool())for(const auto& hole:asked.value("holes").toArray())if(hole.toObject().value("clear").toBool())return true;
    return false;
}
// Only the part of the window that comes free is drawn again. Left to Windows all of it was, which took a remote desktop a
// quarter of the time between two pictures of the screen, for each one while a dialog was moved over it.
inline void native_cut(HWND host,const QVector<NativeHole>& holes) {
    // As wide and high as any window gets: a shape of the present size would cut off what the window grows by later.
    constexpr int most=32000;
    HRGN before=CreateRectRgn(0,0,0,0),shape=CreateRectRgn(0,0,most,most),fresh=CreateRectRgn(0,0,0,0);
    if(GetWindowRgn(host,before)==ERROR)SetRectRgn(before,0,0,most,most);
    for(const auto& hole:holes) {
        const auto& r=hole.place;const int round=2*(hole.radius+1);
        HRGN cut=hole.radius>0?CreateRoundRectRgn(r.left(),r.top(),r.left()+r.width()+1,r.top()+r.height()+1,round,round)
            :CreateRectRgn(r.left(),r.top(),r.left()+r.width(),r.top()+r.height());
        CombineRgn(shape,shape,cut,RGN_DIFF);DeleteObject(cut);
    }
    CombineRgn(fresh,shape,before,RGN_DIFF);
    if(holes.isEmpty() || !SetWindowRgn(host,shape,FALSE)){if(holes.isEmpty())SetWindowRgn(host,nullptr,FALSE);DeleteObject(shape);} // Windows owns it once set.
    RedrawWindow(host,nullptr,fresh,RDW_INVALIDATE|RDW_ERASE|RDW_ALLCHILDREN);
    DeleteObject(fresh);DeleteObject(before);
}
#endif
// Whether a window is the one in front. On Windows it is asked of the system: a window can keep thinking that
// it is active when another program takes its place while their input is joined.
inline bool window_in_front(QQuickWindow* window) {
#ifdef Q_OS_WIN
    return window && front_window()==reinterpret_cast<HWND>(window->winId());
#else
    return window && window->isActive();
#endif
}
inline QQuickWindow* linxterm_window() { return linxterm_window_named(QStringLiteral("LinXTermMainWindow")); }
// The popups that are open in a window; the second of each says whether it is a tooltip. Whatever is open lies in Qt's overlay,
// so only that is looked at. This is asked up to forty times a second while a remote desktop or Chrome is in a tab, and going
// through every object of the window took half of its thread's time.
inline QList<QPair<QQuickItem*,bool>> linxterm_open_popups(QQuickWindow* window) {
    // Kept with a popup once it was found among the window's objects: 1 a popup, 2 a tooltip. Below zero, how often it was not
    // found there: the tooltip that is shared belongs to the QML engine, and WorkspaceWindow adds it.
    static constexpr char mark[]="_linxterm_popup";
    QList<QPair<QQuickItem*,bool>> open;QQuickItem* overlay=nullptr;
    for(auto* item:window->contentItem()->childItems())if(item->inherits("QQuickOverlay"))overlay=item;
    if(!overlay)return open;
    bool searched=false;
    for(auto* item:overlay->childItems()) {
        if(!item->isVisible() || !item->inherits("QQuickPopupItem"))continue;
        int kind=item->property(mark).toInt();
        if(kind<=0 && kind>-5) {
            if(!searched)for(auto* object:window->findChildren<QObject*>()) {
                if(!object->inherits("QQuickPopup") || !object->property("visible").toBool())continue;
                auto* content=qvariant_cast<QQuickItem*>(object->property("contentItem"));
                if(auto* place=content?content->parentItem():nullptr)place->setProperty(mark,object->inherits("QQuickToolTip")?2:1);
            }
            searched=true;
            const int found=item->property(mark).toInt();
            if(found<=0)item->setProperty(mark,kind-1);
            kind=found;
        }
        if(kind>0)open.append({item,kind==2});
    }
    return open;
}
inline QString linxterm_window_info(const QString& name) {
    QJsonObject result;auto* window=linxterm_window_named(name);
    if(window) {
        bool blockingPopup=false;QJsonArray popupRects;
        for(const auto& [item,tip]:linxterm_open_popups(window)) {
            // A tooltip does not stop the desktop below it taking the mouse, but it still needs room:
            // a native desktop window would otherwise cut it off where it overlaps.
            if(!tip)blockingPopup=true;
            // Where it is drawn, so that a native window on top can leave that part clear.
            const auto place=item->mapRectToScene(item->boundingRect());
            // How round its corners are, so that the hole for it is too.
            auto* background=qvariant_cast<QQuickItem*>(item->property("background"));
            const double radius=background?background->property("radius").toDouble():0;
            popupRects.append(QJsonObject{{"x",place.x()},{"y",place.y()},{"width",place.width()},{"height",place.height()},{"radius",radius},
                {"clear",background && background->property("color").value<QColor>().alpha()<255}});
        }
        bool nativeActive=window->isActive();
#ifdef Q_OS_WIN
        DWORD foregroundPid=0;const auto foreground=front_window();
        GetWindowThreadProcessId(foreground,&foregroundPid);
        const auto native=reinterpret_cast<HWND>(window->winId());
        nativeActive=foregroundPid==GetCurrentProcessId() &&
            (foreground==native || IsChild(native,foreground) || GetAncestor(foreground,GA_ROOTOWNER)==native);
#endif
        const auto point=QCursor::pos();const auto local=window->mapFromGlobal(point);
        const auto screen=window->screen();const auto geometry=screen?screen->geometry():QRect();
        const auto available=screen?screen->availableGeometry():QRect();
        bool maximized=window->windowState()==Qt::WindowMaximized;
#ifdef Q_OS_WIN
        if(QGuiApplication::platformName()==QStringLiteral("windows"))maximized=IsZoomed(reinterpret_cast<HWND>(window->winId()));
#endif
        result={{"ok",true},{"native_active",nativeActive},{"blocking_popup",blockingPopup},{"popup_rects",popupRects},{"x",window->x()},{"y",window->y()},{"width",window->width()},{"height",window->height()},{"scale",window->devicePixelRatio()},
            {"maximized",maximized},{"visibility",int(window->visibility())},
            {"available_x",available.x()},{"available_y",available.y()},{"available_width",available.width()},{"available_height",available.height()},
            {"cursor_shape",int(window->cursor().shape())},{"mouse_x",local.x()},{"mouse_y",local.y()},{"visible",window->isVisible()},
            {"screen_x",geometry.x()},{"screen_y",geometry.y()},{"screen_width",geometry.width()},{"screen_height",geometry.height()}};
    } else result={{"ok",false}};
    return QString::fromUtf8(QJsonDocument(result).toJson(QJsonDocument::Compact));
}
inline QString local_time_stamp() {
    return QDateTime::currentDateTime().toString(QStringLiteral("yyyy-MM-dd_HH-mm-ss"));
}
// Whether destroying the window's items may crash: Qt 6.4, Ubuntu 24.04's, does so
// while a screen reader is connected to it through the accessibility bus.
inline bool teardown_may_crash() {
#if QT_VERSION < QT_VERSION_CHECK(6, 5, 0)
    return QAccessible::isActive();
#else
    return false;
#endif
}
#endif
