#ifndef LINXTERM_BUG_ART_H
#define LINXTERM_BUG_ART_H

#include <QFontDatabase>
#include <QPainter>
#include <QPainterPath>
#include <algorithm>
#include <cmath>

// Original pixel art for Fake virus. All measurements except the sprites
// are in the same space as the scene (1440 by 810 at the reference size).
namespace bug_art {
inline double seed(int i) {
    quint32 n = (quint32(i) + 187) * 2654435761u;
    n = (n ^ (n >> 16)) * 2246822519u;
    return (n ^ (n >> 13)) / 4294967296.;
}

inline double ease(double a, double b, double t) {
    double s = std::clamp((t - a) / (b - a), 0., 1.);
    return s * s * (3 - 2 * s);
}

inline void label(QPainter &p, QRectF box, int size, QColor color, const QString &text) {
    QFont font = QFontDatabase::systemFont(QFontDatabase::FixedFont);
    font.setPixelSize(size);
    font.setBold(true);
    double width = QFontMetricsF(font).horizontalAdvance(text);
    if (width>box.width())
        font.setPixelSize(std::max(1,int(size*box.width()/width)));
    p.setFont(font);
    p.setPen(color);
    p.drawText(box, Qt::AlignCenter, text);
}

struct Shell { QRgb glow, light, body, shade; };
inline constexpr Shell shells[] = {
    {0xf1ff93,0xb4fa39,0x57c925,0x10764b},
    {0xffe1c4,0xff9468,0xff4753,0xb52155},
    {0xfffcc0,0xffdb42,0xff931e,0xc4451c},
    {0xcafffe,0x4defff,0x039ee8,0x4944aa},
    {0xffdbff,0xf690fa,0xb75df8,0x5e329e}
};

// The two tripods alternate as the beetle runs. Its pupils, antennae and
// jaw can move independently, including when only the eyes are visible.
inline QImage beetle(int palette, int stride, bool biting, int look, int blink) {
    const Shell c = shells[palette];
    const QRgb ink = 0x100e26, white = 0xfffeed;
    QImage im(32,28,QImage::Format_ARGB32_Premultiplied);
    im.fill(Qt::transparent);
    QPainter p(&im);
    auto block = [&](int x, int y, int w, int h, QRgb color) {
        p.fillRect(x,y,w,h,QColor::fromRgb(color));
    };
    auto box = [&](int x,int y,int w,int h,QRgb color) {
        block(x+2,y,w-4,h,color);
        block(x+1,y+1,w-2,h-2,color);
        block(x,y+2,w,h-4,color);
    };
    for (int side : {-1,1}) {
        int lift = stride * side;
        int tip = 16 + side * (10+lift);
        block(15+side*6,5,2,5,ink);
        block(14+side*8,3+lift,4,3,ink);
        block(tip-2,1+lift,4,4,ink);
        block(tip-1,2+lift,2,2,c.light);
        for (int i=0; i<3; ++i) {
            int x = 16 + side*(i==1 ? 13 : 11);
            int y = 11 + i*5 + (i==1 ? -lift : lift);
            block(side<0 ? x-1 : x-4,y,6,3,ink);
            block(x-1,y+2,3,3,ink);
            block(x-1,y+2,2,2,c.body);
            block(x-1+side,y+4,3,1,c.glow);
        }
    }
    box(4,5,24,20,ink);
    box(5,6,22,18,c.shade);
    box(5,6,22,16,c.body);
    box(6,6,20,11,c.light);
    block(10,6,11,2,c.glow);
    block(6,10,2,5,c.glow);
    block(21,9,2,2,c.glow);
    for (int eye : {0,1}) {
        int x = 8+eye*8;
        if (blink & (1<<eye)) {
            block(x,16,8,2,ink);
            block(x+1,15,6,1,ink);
        } else {
            box(x,10,8,10,ink);
            box(x+1,11,6,8,white);
            block(x+2+look,13,3,5,ink);
            block(x+2+look,13,2,2,white);
        }
    }
    if (biting) {
        box(10,19,12,8,ink);
        block(12,19,2,3,white);
        block(18,19,2,3,white);
        block(13,24,6,2,0xff5269);
        block(14,24,2,1,0xffb0ad);
    } else {
        block(12,20,8,2,ink);
        block(13,20,2,2,white);
        block(17,20,2,2,white);
    }
    return im;
}

// A board under the window, with four banks of gold contacts and routed
// traces running out from a square processor. Painted just once per run.
inline void board(QPainter &p, double w, double h) {
    const QColor dark("#080b1b"), edge("#345771"), teal("#21dcca");
    QRadialGradient bg(w/2,h/2,.65*std::hypot(w,h));
    bg.setColorAt(0,QColor("#172c45"));
    bg.setColorAt(.52,QColor("#0b182d"));
    bg.setColorAt(1,QColor("#050817"));
    p.fillRect(QRectF(0,0,w,h),bg);
    p.translate(w/2,h/2);
    for(int x=0; x<w; x+=24)
        for(int y=0; y<h; y+=24)
            p.fillRect(QRectF(x-w/2,y-h/2,2,2),QColor("#24324a"));
    for (int side=0; side<4; ++side) {
        p.rotate(90);
        double reach = (side%2 ? h : w)/2;
        for (int i=-11; i<=11; ++i) {
            int k = side*101+i;
            double x = 10*i, y = -157-50*seed(k);
            double run = 50 + std::abs(i)*(reach-170)/13;
            double direction = i<0 ? -1 : 1;
            double end = x + direction*run;
            QPainterPath trace;
            trace.moveTo(x,-114);
            trace.lineTo(x,y);
            trace.lineTo(end,y-run);
            trace.lineTo(end,y-run-22-180*seed(k+120));
            QPointF via = trace.currentPosition();
            p.setBrush(Qt::NoBrush);
            p.setPen(QPen(dark,6));
            p.drawPath(trace);
            p.setPen(QPen(i%5 ? QColor("#214760") : QColor("#247a83"),2));
            p.drawPath(trace);
            p.setBrush(dark);
            p.drawEllipse(via,4.,4.);
            if (i%3==0) {
                p.fillRect(QRectF(x-3,y-2,6,5),QColor("#46a7ab"));
                p.fillRect(QRectF(x-2,y-1,4,3),teal);
            }
            p.fillRect(QRectF(x-3,-140,6,24),dark);
            p.fillRect(QRectF(x-2,-138,4,19),QColor("#967657"));
            p.fillRect(QRectF(x-2,-134,4,6),QColor("#ffcd7b"));
        }
        for (int i=0;i<17;++i) {
            double x = (seed(side*20+i+501)-.5)*reach*1.8;
            double y = -193-seed(side*20+i+601)*(reach-190);
            p.fillRect(QRectF(x-2,y-1,22,11),dark);
            p.fillRect(QRectF(x,y,18,7),edge);
            p.fillRect(QRectF(x+4,y,10,7),QColor("#161f39"));
        }
    }
    for (int i=0;i<4;++i) {
        const QColor layers[] = {dark,edge,QColor("#0b1427"),QColor("#13233a")};
        const double r = 122-i*4;
        p.fillRect(QRectF(-r,-r,2*r,2*r),layers[i]);
    }
    p.fillRect(-98,-98,8,8,edge);
    p.setPen(QPen(QColor("#25646e"),2));
    p.drawRoundedRect(QRectF(-91,-85,182,170),12,12);
    label(p,{-90,-70,180,104},68,teal,">_");
    label(p,{-90,28,180,36},22,QColor("#83b7be"),"LX-42");
}

// The intake spans the window. Hinged teeth feed the bugs into a spinning
// impeller. The glow and air streaks extend ahead of the mouth.
inline void vacuum(QPainter &p, double x, double h, double t, int caught) {
    p.save();
    p.translate(x,h*.5);
    const QColor ink("#090f23"), mint("#66fff1"), steel("#68889e");
    QLinearGradient beam(-100,0,190,0);
    beam.setColorAt(0,Qt::transparent);
    beam.setColorAt(.24,QColor(7,32,55,170));
    beam.setColorAt(.46,QColor(37,252,232,150));
    beam.setColorAt(1,QColor(15,222,250,0));
    p.fillRect(QRectF(-100,-h/2,290,h),beam);
    for(int i=0;i<88;i++) {
        double u = std::fmod(3*t+seed(i),1.);
        double y = (seed(173+i)-.5)*h;
        p.setPen(QPen(QColor(154,255,249,int(170*u)),2));
        p.drawLine(QPointF(225-180*u,y*(1-.58*u*u)),QPointF(205-180*u,y*(1-.62*u*u)));
    }
    QLinearGradient rail(-39,0,40,0);
    rail.setColorAt(0,ink);
    rail.setColorAt(.1,steel);
    rail.setColorAt(.22,QColor("#dbe7ea"));
    rail.setColorAt(.27,steel);
    rail.setColorAt(.55,QColor("#354f69"));
    rail.setColorAt(.82,ink);
    rail.setColorAt(1,mint);
    p.fillRect(QRectF(-39,-h/2,79,h),rail);
    p.fillRect(QRectF(36,-h/2,4,h),Qt::white);
    for(int i=-int(h/44);i<=int(h/44);i++){
        int y=i*24;
        p.fillRect(-12,y-9,27,17,ink);
        p.fillRect(-10,y-7,24,4,steel);
        p.fillRect(-8,y+1,18,3,(i+int(t*20))%4 ? QColor("#286f86") : mint);
        p.fillRect(21,y-9,12,15,QColor("#1ab2b7"));
        p.fillRect(21,y-9,12,4,mint);
    }
    p.setRenderHint(QPainter::Antialiasing);
    p.setPen(QPen(ink,5));
    p.setBrush(steel);
    p.drawRoundedRect(QRectF(-59,-119,118,238),18,18);
    p.setBrush(ink);
    p.drawRoundedRect(QRectF(-49,-109,98,218),12,12);
    for(int i=0;i<5;i++) {
        p.fillRect(-42+18*i,-96,12,12,QColor("#ffba41"));
        p.fillRect(-42+18*i,-96,12,4,QColor("#fff3aa"));
    }
    p.setPen(QPen(QColor("#b6d5de"),6));
    p.drawEllipse(QPointF(),72,72);
    p.setPen(QPen(mint,3));
    p.drawEllipse(QPointF(),63,63);
    p.save();
    p.rotate(t*673);
    p.setPen(Qt::NoPen);
    p.setBrush(QColor("#3493a6"));
    for(int i=0;i<8;++i){
        p.rotate(45);
        QPainterPath fan;
        fan.moveTo(0,0);
        fan.quadTo(-30,-23,-13,-55);
        fan.quadTo(0,-62,19,-55);
        fan.quadTo(-9,-28,0,0);
        p.drawPath(fan);
    }
    p.restore();
    p.setBrush(ink);
    p.drawEllipse(QPointF(),17,17);
    p.setBrush(mint);
    p.drawEllipse(QPointF(),6,6);
    label(p,{-47,72,94,34},24,mint,QString("%1").arg(caught,3,10,QLatin1Char('0')));
    p.restore();
}

inline void report(QPainter &p, double w, double h, double t) {
    double f = ease(15,15.32,t)*(1-ease(17.95,18.24,t));
    if (f<=0) return;
    p.save();
    p.setOpacity(f);
    p.translate(w*.5,h*.5);
    double z = std::min(1.,w/670.)*(.87+.13*f+.055*std::sin(3.14*f));
    p.scale(z,z);
    const QColor green("#9afa65");
    p.fillRect(-301,-62,614,148,QColor(8,9,30,105));
    p.fillRect(-307,-74,614,148,QColor("#0a1122"));
    p.fillRect(-302,-69,604,138,green);
    p.fillRect(-299,-66,598,132,QColor("#101b30"));
    for(int i=0;i<8;i++)
        p.fillRect(-265+i*8,(i<3 ? i : 6-i)*8-4,10,10,green);
    label(p,{-186,-48,456,58},36,green,"All bugs removed.");
    if(t>=16.06) label(p,{-193,11,470,40},21,QColor("#fff7d6"),"Except the undocumented features.");
    p.restore();
}
} // namespace bug_art
#endif
