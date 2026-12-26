#ifndef LINXTERM_DIALUP_DESK_H
#define LINXTERM_DIALUP_DESK_H

#include <QFontDatabase>
#include <QPainter>
#include <QPainterPath>
#include <algorithm>
#include <cmath>

// Original desk hardware drawn in a 1440 by 810 coordinate system. The
// receiver, fingers and cord share the same moving attachment points.
namespace dialup {
inline double ease(double a, double b, double t) {
    const double f = std::clamp((t - a) / (b - a), 0., 1.);
    return f * f * (3 - 2 * f);
}

inline QLinearGradient finish(double y, double height, QColor top, QColor bottom) {
    QLinearGradient g(0, y, 0, y + height);
    g.setColorAt(0, top);
    g.setColorAt(1, bottom);
    return g;
}

inline void box(QPainter &p, QRectF rect, double radius, const QBrush &fill,
                const QColor &edge = Qt::transparent, double stroke = 1) {
    p.setPen(edge.alpha() ? QPen(edge, stroke) : QPen(Qt::NoPen));
    p.setBrush(fill);
    p.drawRoundedRect(rect, radius, radius);
}

inline void glow(QPainter &p, double x, double y, double rx, double ry, QColor color) {
    p.save();
    p.translate(x, y);
    p.scale(rx, ry);
    QRadialGradient g(0, 0, 1);
    g.setColorAt(0, color);
    color.setAlpha(color.alpha() / 3);
    g.setColorAt(.52, color);
    color.setAlpha(0);
    g.setColorAt(1, color);
    p.fillRect(QRectF(-1, -1, 2, 2), g);
    p.restore();
}

inline void label(QPainter &p, QRectF r, QString text, int size, QColor color, bool mono = false,
                  int alignment = Qt::AlignCenter) {
    QFont font = QFontDatabase::systemFont(mono ? QFontDatabase::FixedFont : QFontDatabase::GeneralFont);
    font.setPixelSize(size);
    font.setBold(true);
    p.setFont(font);
    p.setPen(color);
    p.drawText(r, alignment, text);
}

inline void led(QPainter &p, double x, double y, bool on, QColor color) {
    box(p, {x-8,y-8,16,17}, 7.8, QColor("#090f14"), QColor("#696763"), 1.6);
    if (on) glow(p, x, y, 25, 23, color);
    box(p, {x-5.5,y-5.5,11,11}, 5.5, on ? color.lighter(145) : color.darker(540));
    box(p, {x-3.2,y-4,4,2.5}, 1.2, QColor(255,255,255,on ? 227 : 50));
}

inline void modemCase(QPainter &p) {
    glow(p, 491, 759, 475, 51, QColor(0,0,0,235));
    box(p, {174,732,637,34}, 6, QColor("#14151b"));
    QPainterPath shell;
    shell.moveTo(134,694);
    shell.lineTo(172,630);
    shell.quadTo(175,623,190,623);
    shell.lineTo(793,623);
    shell.quadTo(804,623,810,632);
    shell.lineTo(846,694);
    shell.closeSubpath();
    p.fillPath(shell, finish(623,71,"#a19c90","#eee8d8"));
    for (int i = 0; i < 26; ++i) {
        const double x = 478 + 11 * i;
        p.setPen(QPen(QColor("#716f69"), 5, Qt::SolidLine, Qt::RoundCap));
        p.drawLine(QPointF(x,639), QPointF(x+(x-480)*.046,660));
    }
    box(p, {134,681,712,78}, 13, finish(681,78,"#fff9dd","#938d7f"), QColor("#524e48"));
    box(p, {139,688,702,61}, 9, finish(688,61,"#e9e3cb","#bfb8a7"));
    box(p, {324,692,499,54}, 7, finish(692,54,"#14191e","#343d42"), QColor("#827f74"), 3);
    label(p,{155,692,150,33},"LinXTerm",24,"#25313c");
    label(p,{155,721,150,20},"56K   /   V.90",14,"#61493d",true);
    const char *names[] = {"HS","AA","CD","OH","RD","SD","TR","MR"};
    for (int i = 0; i < 8; ++i)
        label(p, {340.+i*59,720,50,22}, names[i], 15, "#e3e6d7", true);
}

inline void indicators(QPainter &p, double t) {
    const bool online = t >= 7.5 && t < 13.;
    const bool active = t < 16.85;
    const bool state[] = {online, false, online, t >= .45 && t < 13.,
                          online && int(t * 13) % 3 != 0, online && int(t * 8) % 4 == 0,
                          active && t > .3, active};
    for (int i = 0; i < 8; ++i)
        led(p, 365+i*59, 709, state[i], i==4 || i==5 ? "#ff8e10" : i==2 ? "#52fc6a" : "#ff2917");
}

inline void telephone(QPainter &p) {
    glow(p, 1103, 759, 248, 44, QColor(0,0,0,241));
    box(p, {961,723,279,44}, 19, QColor("#260913"));
    QPainterPath body;
    body.moveTo(949,728);
    body.lineTo(977,618);
    body.quadTo(980,606,996,606);
    body.lineTo(1206,606);
    body.quadTo(1222,606,1225,621);
    body.lineTo(1253,729);
    body.quadTo(1255,758,1227,758);
    body.lineTo(977,758);
    body.quadTo(946,758,949,728);
    auto red = finish(609,149,"#932028","#560b16");
    red.setColorAt(.28,"#ff5742");
    red.setColorAt(.84,"#cb201d");
    red.setColorAt(.89,"#ed372a");
    p.fillPath(body,red);
    box(p,{985,600,232,42},14,finish(600,42,"#550d19","#a11925"));
    for (double x : {1008.,1174.})
        box(p,{x,592,19,30},6,finish(592,30,"#ffbaa2","#941019"));
    box(p,{1035,643,132,93},9,QColor("#670f14"),QColor("#ff7f60"));
    const QString keys = "123456789*0#";
    for (int i=0; i<12; ++i) {
        const double x=1043+(i%3)*40, y=649+(i/3)*21;
        box(p,{x,y+2,35,18},4,QColor("#402831"));
        box(p,{x,y,35,17},4,finish(y,17,"#fff8dd","#c9bca6"));
        label(p,{x,y-1,35,18},QString(keys[i]),13,"#222630");
    }
    for (int i=0; i<6; ++i)
        box(p,{1194,675.+i*6,23,3},1.5,QColor("#821015"));
}

inline void handset(QPainter &p, double t, double extraWidth) {
    const double reach = ease(11.9,12.96,t);
    const double lift = ease(13.,13.72,t);
    const double angle = -48 * lift;
    const QPointF centre(1101 + 110 * lift, 593 - 204 * lift);
    const QPointF hand = centre + QPointF(465 + extraWidth,-112) * (1 - reach);
    QTransform toDesk;
    toDesk.translate(centre.x(), centre.y());
    toDesk.rotate(angle);

    // Spiral around a flexible centreline. The upper end follows the mouthpiece.
    const QPointF end = toDesk.map(QPointF(-145,16));
    QPainterPath line(QPointF(963,730));
    line.cubicTo(823,864,874,612-116*lift,end.x(),end.y());
    QPainterPath coil;
    for (int i=0; i<=380; ++i) {
        const double f = i / 380.;
        const double r = 7.5 * std::min(1., 10 * std::min(f,1-f));
        const QPointF point = line.pointAtPercent(f) + QPointF(r * std::sin(207*f),r * std::cos(207*f));
        if (i==0) coil.moveTo(point);
        else coil.lineTo(point);
    }
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(QColor("#390910"), 5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.drawPath(coil);
    p.setPen(QPen(QColor("#ef4931"), 2));
    p.drawPath(coil.translated(-.6,-1));

    if (reach > 0) {
        p.save();
        p.translate(hand);
        p.rotate(29 - 5 * lift);
        box(p,{-57,-61,191,100},46,finish(-61,100,"#f2ac79","#91422c"),"#562b25",2);
        box(p,{89,-64,76,110},10,finish(-64,110,"#fff6d4","#b4a994"),"#313842",2);
        box(p,{126,-79,950,139},16,finish(-79,139,"#476598","#162638"),"#152232",2);
        box(p,{138,-74,5,129},2,QColor("#607ca4"));
        box(p,{103,12,14,14},7,QColor("#eee7d5"),"#8a7862");
        p.restore();
    }

    p.save();
    p.setTransform(toDesk, true);
    QPainterPath grip;
    grip.moveTo(-166,9);
    grip.cubicTo(-166,-34,-116,-43,-71,-40);
    grip.quadTo(0,-49,71,-40);
    grip.cubicTo(116,-43,166,-34,166,9);
    grip.lineTo(101,21);
    grip.quadTo(92,-4,54,-5);
    grip.quadTo(0,-9,-54,-5);
    grip.quadTo(-92,-4,-101,21);
    grip.closeSubpath();
    p.fillPath(grip.translated(0,6),QColor("#5c0913"));
    auto red = finish(-44,69,"#ffb49b","#8a0c13");
    red.setColorAt(.16,"#ff5242");
    red.setColorAt(.48,"#eb201d");
    p.fillPath(grip,red);
    for (int side : {-1,1}) {
        p.save();
        p.translate(side * 133,11);
        p.rotate(side * 9.);
        box(p,{-38,-16,76,42},13,finish(-16,42,"#ed271a","#850917"));
        box(p,{-40,6,80,25},9,finish(6,25,"#ff5534","#670a17"),"#710613");
        box(p,{-34,28,68,5},2,QColor("#450c17"));
        box(p,{-33,10,51,3},1.5,QColor(255,207,181,131));
        p.restore();
    }
    p.restore();

    if (reach > 0) {
        p.save();
        p.translate(hand);
        p.rotate(angle);
        // The fingers close around the receiver just before it lifts.
        for (int i=3; i>=0; --i) {
            const double x = -51. + i*24, y = -57. - 4*std::sin(i) - 15*(1-reach);
            box(p,{x,y,27,54.-i*2},12,finish(y,55,"#ffc597","#bc6848"),"#843f2c",1.4);
            box(p,{x+5,y+30-i*2,15,15},6,QColor("#f2ad89"));
        }
        box(p,{-1,-15,69,33},15,finish(-15,33,"#ffc397","#cb7352"),"#8a432e",1.5);
        box(p,{5,-9,17,17},7,QColor("#ffcbab"));
        p.restore();
    }
    if (t > 13.25 && t < 16.85) {
        p.save();
        p.translate(1250,194);
        const double appear = ease(13.25,13.6,t);
        p.setOpacity(1 - ease(16.3,16.85,t));
        p.scale(appear,appear);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor("#fff9dc"));
        p.drawPolygon(QPolygonF{{-30,30},{-14,79},{8,28}});
        box(p,{-111,-46,222,92},43,QColor("#fff9dc"));
        label(p,{-111,-46,222,92},"Hello?",43,"#172033");
        p.restore();
    }
}
} // namespace dialup
#endif
