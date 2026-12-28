#ifndef LINXTERM_RDP_DISPLAY_H
#define LINXTERM_RDP_DISPLAY_H
#include <QRect>
#include <QSize>
#include <algorithm>

// RDP display-control requires an even width and a minimum 200-pixel desktop.
// Keep the software framebuffer bounded to 4K on both platforms.
inline QSize rdp_display_size(double width,double height,double scale=1) {
    return QSize(std::clamp(qRound(width*scale),200,3840)&~1,
                 std::clamp(qRound(height*scale),200,2160));
}
// Where a desktop larger than the tab goes in it: as large as fits, in its own shape, in the middle. A picture's
// edge of a pixel or two is not worth a strip beside it, and one that fits needs no shrinking.
inline QRect rdp_place_in(QSize desktop,QSize tab) {
    if(desktop.isEmpty() || tab.isEmpty() || (desktop.width()<=tab.width()+2 && desktop.height()<=tab.height()+2))return QRect(QPoint(0,0),tab);
    const QSize fitted=desktop.scaled(tab,Qt::KeepAspectRatio);
    if(tab.width()-fitted.width()<=2 && tab.height()-fitted.height()<=2)return QRect(QPoint(0,0),tab);
    return QRect(QPoint((tab.width()-fitted.width())/2,(tab.height()-fitted.height())/2),fitted);
}
inline int rdp_physical_mm(int pixels) { return std::max(10,pixels*254/960); }
// A remote computer still bringing its session back takes no notice of a new size, for up to half a minute
// when it was idle for hours. So it is asked again after 1, 2, 4 and then every 8 seconds, seven times in all.
inline constexpr int RDP_RESIZE_TRIES=7;
inline int rdp_resize_wait_ms(int tries) { return tries<1 ? 0 : 1000<<std::min(tries-1,3); }
#endif
