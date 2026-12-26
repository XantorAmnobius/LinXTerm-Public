#ifndef LINXTERM_SPACE_ART_H
#define LINXTERM_SPACE_ART_H

#include "bug_art.h"

// Local coordinates for the little rescue ship, its passenger and the
// power lead. The tether and glove follow their attachment points even
// while the astronaut tumbles after unplugging the stars.
namespace space_art {
using bug_art::ease;
using bug_art::seed;
inline constexpr double turn = 6.283185307179586;
inline constexpr double unplug = 22.1;

inline void glow(QPainter &p, QPointF at, double rx, double ry, QColor color) {
    if(rx<=0 || ry<=0) return;
    p.save();
    p.translate(at);
    p.scale(rx,ry);
    QRadialGradient g(0,0,1);
    g.setColorAt(0,color);
    color.setAlpha(color.alpha()/3);
    g.setColorAt(.42,color);
    color.setAlpha(0);
    g.setColorAt(1,color);
    p.fillRect(QRectF(-1,-1,2,2),g);
    p.restore();
}

inline void glint(QPainter &p, QPointF at, double size, QColor color) {
    glow(p,at,size,size,color);
    p.save();
    p.translate(at);
    p.scale(size,size);
    p.setPen(Qt::NoPen);
    p.setBrush(QColor(255,255,246,231));
    p.drawPolygon(QPolygonF{{-1,0},{-.092,-.07},{0,-1.3},{.092,-.07},{1,0},
                            {.092,.07},{0,1.3},{-.092,.07}});
    p.restore();
}

inline void planet(QPainter &p, QPointF at, double radius, bool ringed) {
    p.save();
    p.translate(at);
    p.scale(radius/100,radius/100);
    p.rotate(ringed ? -23 : 17);
    const QColor night("#0c0a2a");
    glow(p,{},130,130,ringed ? QColor("#f98683") : QColor("#24c8ff"));
    auto bands = [&](int angle) {
        for (int i=0; i<25; ++i) {
            double r=130+2.8*i;
            if (i==15 || i==16)continue;
            p.setPen(QPen(QColor(255,186+int(54*seed(i)),174,int(55+147*seed(i+6))),2.));
            p.drawArc(QRectF(-r,-r*.21,r*2,r*.42),angle*16,180*16);
        }
    };
    p.setBrush(Qt::NoBrush);
    if (ringed) bands(0);
    p.save();
    QPainterPath sphere;
    sphere.addEllipse(QPointF(),100,100);
    p.setClipPath(sphere,Qt::IntersectClip);
    QLinearGradient gas(0,-100,0,100);
    gas.setColorAt(0,ringed?QColor("#ffdec2"):QColor("#c0faff"));
    gas.setColorAt(.39,ringed?QColor("#ee8660"):QColor("#32b2fb"));
    gas.setColorAt(1,ringed?QColor("#612964"):QColor("#3048af"));
    p.fillPath(sphere,gas);
    for (int i=0;i<40;++i) {
        double y=seed(121+i)*200-100;
        p.setPen(QPen(i%2 ? QColor(51,16,81,55) : QColor(255,246,194,65),1+5*seed(43+i)));
        QPainterPath stripe;
        stripe.moveTo(-105,y);
        stripe.cubicTo(-31,y+7,51,y+18,105,y);
        p.drawPath(stripe);
    }
    QRadialGradient shade(ringed ? 77 : -77,-58,166);
    shade.setColorAt(0,QColor(255,255,245,92));
    shade.setColorAt(.39,QColor(12,9,53,6));
    shade.setColorAt(.67,QColor(13,5,47,220));
    shade.setColorAt(.91,night);
    shade.setColorAt(1,QColor("#201342"));
    p.fillPath(sphere,shade);
    p.setPen(QPen(ringed?QColor("#ffdbbd"):QColor("#99f5ff"),3));
    p.drawArc(QRectF(-99,-99,198,198),(ringed?-10:96)*16,94*16);
    p.restore();
    if (ringed) bands(180);
    p.restore();
}

inline void ship(QPainter &p, double t, double thrust) {
    const QColor dark("#121930"), blue("#2ddcf9"), orange("#ff7535");
    p.save();
    glow(p,{-109,0},84*(1-thrust),33,QColor(31,159,255,175));
    for(int j=0;j<3;j++) {
        double reach=(45+14*std::sin(t*38))*(1.-j*.23)*(1-thrust);
        double width=18.-j*4;
        p.setPen(Qt::NoPen);
        p.setBrush(j==0 ? QColor("#1c7bfc") : j==1 ? blue : QColor("#ecffff"));
        p.drawPolygon(QPolygonF{{-68,-width},{-88-reach,0},{-68,width}});
    }
    p.setPen(QPen(dark,4));
    p.setBrush(QColor("#65738d"));
    p.drawRoundedRect(-83,-23,33,46,5,5);
    for(int side:{-1,1}) {
        p.save();
        p.scale(1,side);
        p.setBrush(orange);
        p.drawPolygon(QPolygonF{{-66,18},{-72,54},{5,30},{-27,10}});
        p.setBrush(QColor("#65738d"));
        p.drawRoundedRect(-36,34,43,17,6,6);
        if (thrust>0) {
            double reach=(113+9*std::sin(41*t))*thrust;
            glow(p,{39,43},reach,24,QColor(65,213,255,166));
            p.setPen(Qt::NoPen);
            p.setBrush(blue);
            p.drawPolygon(QPolygonF{{6,34},{6+reach,43},{6,52}});
            p.setBrush(Qt::white);
            p.drawPolygon(QPolygonF{{6,39},{6+reach*.65,43},{6,47}});
        }
        p.restore();
    }
    QLinearGradient shell(0,-40,0,39);
    shell.setColorAt(0,QColor("#ffffff"));
    shell.setColorAt(.42,QColor("#d7e9f9"));
    shell.setColorAt(1,QColor("#7288b7"));
    p.setBrush(shell);
    QPainterPath hull;
    hull.moveTo(-63,-28);
    hull.cubicTo(4,-59,65,-23,87,0);
    hull.cubicTo(65,23,4,59,-63,28);
    hull.closeSubpath();
    p.drawPath(hull);
    p.setBrush(orange);
    p.drawRect(-51,-31,12,62);
    p.setBrush(QColor("#314168"));
    p.drawEllipse(QPointF(20,-3),26,26);
    p.setPen(QPen(blue,3));
    p.setBrush(QColor("#10264a"));
    p.drawEllipse(QPointF(20,-3),19,19);
    p.setPen(QPen(QColor("#f0ffff"),3));
    p.drawPolyline(QPolygonF{{9,-11},{16,-4},{9,3}});
    p.drawLine(18,4,29,4);
    p.setPen(QPen(dark,3));
    p.setBrush(blue);
    p.drawEllipse(QPointF(-18,1),6,6);
    p.restore();
}

inline void astronaut(QPainter &p, QPointF hand, double t, double shock) {
    const QColor ink("#10162b"), suit("#f5f5ff"), trim("#97a7c6"), gold("#ffc455");
    p.setPen(QPen(ink,4));
    p.setBrush(trim);
    p.drawRoundedRect(-49,-3,78,69,12,12);
    for (int sign:{-1,1}) {
        p.save();
        p.translate(17*sign,49);
        p.rotate(-sign*(14+15*std::sin(t*4+sign)));
        p.setBrush(suit);
        p.drawRoundedRect(-11,0,23,34,8,8);
        p.setBrush(trim);
        p.drawRoundedRect(-14,20,32,17,5,5);
        p.restore();
    }
    QLinearGradient fabric(-36,0,36,0);
    fabric.setColorAt(0,trim); fabric.setColorAt(.55,suit); fabric.setColorAt(1,QColor("#b5dcff"));
    p.setBrush(fabric);
    p.drawRoundedRect(-35,-2,70,68,17,17);
    p.setBrush(ink);
    p.drawRoundedRect(-20,27,40,25,4,4);
    p.fillRect(-15,33,18,5,QColor("#5bf9ec"));
    p.fillRect(8,33,6,6,gold);
    p.fillRect(-15,42,29,4,trim);
    // The right glove snags the cord. Its target is in helmet coordinates.
    for(int side : {-1,1}) {
        QPointF shoulder(25*side,23);
        QPointF glove = side==1 ? hand : QPointF(-69,23*std::sin(t*3)-shock*49);
        QPainterPath arm;
        arm.moveTo(shoulder);
        arm.quadTo((glove+shoulder)*.5+QPointF(5*side,24),glove);
        p.setPen(QPen(ink,25,Qt::SolidLine,Qt::RoundCap));
        p.drawPath(arm);
        p.setPen(QPen(suit,17,Qt::SolidLine,Qt::RoundCap));
        p.drawPath(arm);
        p.setPen(QPen(ink,3));
        p.setBrush(trim);
        p.drawEllipse(glove,13,13);
        p.setBrush(suit);
        p.drawEllipse(glove+QPointF(3*side,-2),11,11);
    }
    p.translate(0,-28);
    p.setPen(QPen(ink,4));
    p.setBrush(fabric);
    p.drawEllipse(QPointF(),62,60);
    for (int s : {-1,1}) {
        p.setBrush(trim);
        p.drawRoundedRect(60*s-7,-13,14,27,4,4);
    }
    p.setPen(QPen(gold,5));
    p.setBrush(QColor("#071434"));
    p.drawEllipse(QPointF(3,0),52,49);
    auto bug=bug_art::beetle(0,int(t*7)%3-1,t>unplug,t>unplug ? -1 : 1,
                               t>20.07 && t<20.21 ? 3 : 0);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    p.drawImage(QRectF(-41,-39,88,77),bug);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(QColor(230,252,255,201),5,Qt::SolidLine,Qt::RoundCap));
    p.drawArc(QRectF(-43,-43,92,86),106*16,45*16);
    p.setPen(QPen(QColor("#7cdafc"),2));
    p.drawArc(QRectF(-44,-44,94,87),283*16,46*16);
    if (shock>.15) {
        p.save();
        p.translate(57,-59);
        p.rotate(16);
        p.scale(shock,shock);
        p.setPen(QPen(ink,18,Qt::SolidLine,Qt::RoundCap));
        p.drawLine(0,-32,0,-11);
        p.setPen(QPen(gold,11,Qt::SolidLine,Qt::RoundCap));
        p.drawLine(0,-32,0,-11);
        p.drawPoint(0,4);
        p.restore();
    }
}

inline void cable(QPainter &p, const QPainterPath &curve, double width, QColor color) {
    p.setPen(QPen(QColor("#090c1a"),width+5,Qt::SolidLine,Qt::RoundCap));
    p.setBrush(Qt::NoBrush);
    p.drawPath(curve);
    p.setPen(QPen(color,width,Qt::SolidLine,Qt::RoundCap));
    p.drawPath(curve);
}

inline void accident(QPainter &p, double t, double height) {
    const QColor ink("#090e22"), gold("#ffaf2a"), steel("#7590ba");
    const double enter = ease(16.5,18.9,t);
    const double coast = ease(17.7,21.47,t);
    const double tug = ease(21.4,22.16,t);
    const double recoil = ease(unplug,22.63,t);
    const double shock = ease(unplug,22.26,t);
    p.save();
    p.setOpacity(enter*(1-ease(23.06,23.57,t)));
    // Recessed socket, green while live and dark once the pins clear it.
    p.setPen(QPen(ink,5));
    p.setBrush(QColor("#304674"));
    p.drawRoundedRect(340,-69,121,138,20,20);
    p.setBrush(steel);
    p.drawRoundedRect(338,-46,91,94,14,14);
    p.setBrush(ink);
    p.drawRoundedRect(321,-36,74,74,14,14);
    for (int y:{-14,14}) p.fillRect(341,y-4,34,8,QColor("#04050f"));
    QColor led = t<unplug ? QColor("#6fffd0") : QColor("#fa5a40");
    glow(p,{414,-54},34,19,led);
    p.fillRect(397,-58,33,7,led);
    for(int y:{-49,49}) {
        p.setPen(QPen(ink,2)); p.setBrush(steel);
        p.drawEllipse(QPointF(448,y),5,5);
    }
    // The pilot fires the thruster just as the beetle reaches the cable.
    QPointF tugboat(-372-270*(1-enter)-94*tug+22*recoil,6*std::sin(2*t));
    QPointF end(331-16*tug-154*recoil,6+43*recoil);
    QPointF bug(-194-245*(1-enter)+333*coast-26*tug-235*recoil,
                4+11*std::sin(t*3.1)-7*coast+33*recoil);
    QPointF grip=end+QPointF(-108,5);
    double rotation=9*std::sin(t*2)+13*coast-32*tug-141*recoil;
    QTransform pose;
    pose.translate(bug.x(),bug.y());
    pose.rotate(rotation);
    QPointF pack = pose.map(QPointF(-43,32));
    QPainterPath tether(tugboat+QPointF(68,2));
    double slack=1-ease(20.38,21.98,t)+recoil;
    tether.cubicTo(tugboat+QPointF(126,-83*slack),
                   pack+QPointF(-108,128*slack),pack);
    cable(p,tether,4,QColor("#9ce8ff"));
    p.save();
    p.translate(tugboat); p.rotate(5*std::sin(t*2));
    ship(p,t,ease(21.36,21.71,t)*(1-recoil));
    p.restore();
    QPainterPath lead(grip);
    lead.cubicTo(grip+QPointF(-83,0),grip+QPointF(-44,119),QPointF(307,112));
    lead.quadTo(485,103,497,310);
    if(height>310) lead.lineTo(497,height);
    cable(p,lead,14,QColor("#f0742d"));
    // Brass pins emerge from the socket as the plug is pulled to the left.
    p.save();
    p.translate(end);
    p.setPen(QPen(ink,3));
    p.setBrush(gold);
    if(end.x()<320)
        for(int y:{-15,13}) p.drawRoundedRect(QRectF(-4,y-5,std::min(46.,328-end.x()),10),3,3);
    p.setBrush(QColor("#ff7d25"));
    p.drawRoundedRect(-109,-14,50,28,6,6);
    p.setBrush(gold);
    p.drawRoundedRect(-81,-31,81,62,13,13);
    p.setBrush(QColor("#ffeb92"));
    p.drawRoundedRect(-15,-36,14,72,5,5);
    p.setPen(QPen(QColor("#c75521"),4));
    for(int x=-67;x<-26;x+=10) p.drawLine(x,-16,x,16);
    p.restore();
    p.save();
    p.setTransform(pose,true);
    QPointF loose(69,12*std::sin(4*t));
    double snag=ease(21.05,21.42,t)*(1-ease(unplug,22.27,t));
    astronaut(p,loose+(pose.inverted().map(grip)-loose)*snag,t,shock);
    p.restore();
    if(t>unplug && t<22.66) {
        double f=(t-unplug)/.56;
        glow(p,{321,0},118*(1-f),102*(1-f),QColor("#ffda74"));
        p.setPen(QPen(QColor("#fff9a8"),3));
        for(int i=0;i<21;i++) {
            double a=seed(i)*turn;
            QPointF ray(std::cos(a),std::sin(a));
            p.drawLine(QPointF(321,0)+ray*f*120,QPointF(321,0)+ray*(f*120+18*(1-f)));
        }
    }
    p.restore();
}
} // namespace space_art
#endif
