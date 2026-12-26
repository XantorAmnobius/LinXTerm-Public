#ifndef LINXTERM_SUPPORT_ART_H
#define LINXTERM_SUPPORT_ART_H

#include "bug_art.h"

// Drawing primitives shared by the IT support cartoons.
namespace support_art {
inline void line(QPainter &p,QColor color,double width=2) {
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(color,width,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
}

inline void face(QPainter &p,const QPolygonF &points,QBrush fill,QColor edge=Qt::transparent,double width=2) {
    p.setPen(QPen(edge,width,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
    p.setBrush(fill);
    p.drawPolygon(points);
}

inline void plate(QPainter &p,QRectF rect,QBrush fill,double r=0) {
    p.setPen(Qt::NoPen);
    p.setBrush(fill);
    p.drawRoundedRect(rect,r,r);
}

inline QLinearGradient blend(double top,double bottom,QColor a,QColor b) {
    QLinearGradient g(0,top,0,bottom);
    g.setColorAt(0,a);
    g.setColorAt(1,b);
    return g;
}

inline void lettering(QPainter &p,QRectF rect,QString text,int height,QColor color,bool heavy=true) {
    auto font=QFontDatabase::systemFont(QFontDatabase::GeneralFont);
    font.setWeight(heavy?QFont::Black:QFont::DemiBold);
    font.setPixelSize(height);
    const double width=QFontMetricsF(font).horizontalAdvance(text);
    if(width>rect.width())font.setPixelSize(std::max(1,int(height*rect.width()/width)));
    p.setFont(font);
    p.setPen(color);
    p.drawText(rect,Qt::AlignCenter|Qt::TextSingleLine,text);
}

inline void halo(QPainter &p,QPointF at,double r,QColor c) {
    QRadialGradient g(at,r);
    g.setColorAt(0,c);
    c.setAlpha(0);
    g.setColorAt(1,c);
    p.setPen(Qt::NoPen);
    p.setBrush(g);
    p.drawEllipse(at,r,r);
}
}
#endif
