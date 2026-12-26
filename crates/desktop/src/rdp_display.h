#ifndef LINXTERM_RDP_DISPLAY_H
#define LINXTERM_RDP_DISPLAY_H
#include <QSize>
#include <algorithm>

// RDP display-control requires an even width and a minimum 200-pixel desktop.
// Keep the software framebuffer bounded to 4K on both platforms.
inline QSize rdp_display_size(double width,double height,double scale=1) {
    return QSize(std::clamp(qRound(width*scale),200,3840)&~1,
                 std::clamp(qRound(height*scale),200,2160));
}
inline int rdp_physical_mm(int pixels) { return std::max(10,pixels*254/960); }
// A remote computer still bringing its session back takes no notice of a new size, for up to half a minute
// when it was idle for hours. So it is asked again after 1, 2, 4 and then every 8 seconds, seven times in all.
inline constexpr int RDP_RESIZE_TRIES=7;
inline int rdp_resize_wait_ms(int tries) { return tries<1 ? 0 : 1000<<std::min(tries-1,3); }
#endif
