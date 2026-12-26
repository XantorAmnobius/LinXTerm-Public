#ifndef LINXTERM_AQUARIUM_ART_H
#define LINXTERM_AQUARIUM_ART_H

#include "bug_art.h"

// All the creatures are drawn in local coordinates. The aquarium supplies
// their position, depth, facing and the current at each point in the tank.
namespace aquarium {
using bug_art::ease;
using bug_art::seed;

inline void bubble(QPainter &p, QPointF at, double r) {
    p.save();
    p.translate(at);
    QRadialGradient glass(-.08*r,-.19*r,1.2*r);
    glass.setColorAt(0,QColor(43,152,221,5));
    glass.setColorAt(.57,QColor(3,71,140,39));
    glass.setColorAt(.76,QColor(71,227,252,86));
    glass.setColorAt(.96,QColor(242,255,248,178));
    p.setBrush(glass);
    p.setPen(QPen(QColor(205,255,255,153),std::max(.65,.042*r)));
    p.drawEllipse(QPointF(),r,r);
    p.setPen(Qt::NoPen);
    p.setBrush(QColor(252,255,255,218));
    p.rotate(-35);
    p.drawEllipse(QPointF(0,-.73*r),.27*r,.105*r);
    p.drawEllipse(QPointF(.43*r,-.6*r),.088*r,.088*r);
    p.setBrush(QColor(110,250,255,175));
    p.drawEllipse(QPointF(-.04*r,.82*r),.22*r,.07*r);
    p.restore();
}

inline void eye(QPainter &p, double x, double y, double r) {
    p.setPen(Qt::NoPen);
    p.setBrush(QColor("#fffad5"));
    p.drawEllipse(QPointF(x,y),r,r);
    p.setBrush(QColor("#071833"));
    p.drawEllipse(QPointF(x+r*.13,y),r*.76,r*.8);
    p.setBrush(Qt::white);
    p.drawEllipse(QPointF(x+r*.35,y-r*.3),r*.23,r*.23);
}

// Different body profiles, markings and fin rays for the reef fish. Tail
// beats travel out from the joint, with the tips lagging behind the root.
inline void fish(QPainter &p, int kind, double phase) {
    struct Scales { const char *back, *side, *belly, *fin, *stripe; };
    static constexpr Scales colors[] = {
        {"#aa2062","#ff5d54","#ffdd89","#ffb226","#fff4a4"},
        {"#19358d","#1274f4","#7efcfc","#ffb724","#102d83"},
        {"#ce5b19","#ffc62f","#fff5b1","#ff682c","#293264"},
        {"#752798","#ee56aa","#ffa983","#ab51d7","#ffde87"}
    };
    auto c = colors[kind];
    const double beat = std::sin(phase), tip = std::sin(phase-.8);
    const double depth = kind==2 ? 43 : kind==3 ? 24 : 31;
    p.save();
    p.setPen(Qt::NoPen);
    QLinearGradient fin(-84,-24,-39,22);
    fin.setColorAt(0,QColor(c.belly));
    fin.setColorAt(.33,QColor(c.fin));
    fin.setColorAt(1,QColor(c.back));
    p.setBrush(fin);
    QPainterPath tail;
    double end = -79+12*beat*beat;
    tail.moveTo(-37,-6);
    tail.quadTo(-53,-10,end,-30+7*tip);
    tail.quadTo(end+16,5*beat,end,30+7*tip);
    tail.quadTo(-55,11,-37,6);
    p.drawPath(tail);
    p.setPen(QPen(QColor(255,251,199,113),1.3));
    for (int j=-3;j<=3;j++)
        p.drawLine(QPointF(-40,j*2),QPointF(end+11-std::abs(j)*3,j*8+6*tip));
    p.setPen(Qt::NoPen);
    p.setBrush(QColor(c.fin));
    QPainterPath dorsal;
    dorsal.moveTo(-36,-10);
    dorsal.quadTo(-25,-depth-4,-33,-depth-9-(kind==2 ? 18 : 0)+3*beat);
    dorsal.quadTo(7,-depth-14,26,-depth*.68);
    dorsal.lineTo(2,0);
    dorsal.moveTo(-29,7);
    dorsal.quadTo(-17,depth,-32,depth+9);
    dorsal.quadTo(-7,depth+9,17,depth*.65);
    p.drawPath(dorsal);
    if (kind==2) {
        p.setPen(QPen(QColor("#ffe689"),2));
        for(int j:{-1,1})
            p.drawLine(QPointF(-10,j*35),QPointF(-58+6*tip,j*(59+3*beat)));
    }
    QPainterPath body;
    body.moveTo(-47,-6);
    body.cubicTo(-18,-depth*1.2,18,-depth*1.58,49,-4);
    body.quadTo(54,1,47,5);
    body.cubicTo(22,depth*1.29,-19,depth*1.19,-47,6);
    body.closeSubpath();
    QLinearGradient skin(0,-depth,0,depth);
    skin.setColorAt(0,QColor(c.back));
    skin.setColorAt(.44,QColor(c.side));
    skin.setColorAt(.8,QColor(c.belly));
    skin.setColorAt(1,QColor(c.fin));
    p.setBrush(skin);
    p.setPen(QPen(QColor(1,43,83,120),1.2));
    p.drawPath(body);
    p.save();
    p.setClipPath(body,Qt::IntersectClip);
    if (kind==0 || kind==2) {
        for (int i=-2;i<=1;++i) {
            int x = 18*i;
            QPainterPath stripe;
            stripe.moveTo(x,-depth);
            stripe.quadTo(x-16,0,x+1,depth*.84);
            stripe.quadTo(x-2,0,x+12,-depth);
            p.fillPath(stripe,QColor(c.stripe));
        }
    } else if (kind==1) {
        QPainterPath stripe;
        stripe.moveTo(-45,4);
        stripe.cubicTo(-15,-18,18,19,2,-13);
        stripe.lineTo(30,-24);
        stripe.quadTo(-16,-28,-45,4);
        p.fillPath(stripe,QColor(c.stripe));
    } else {
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(c.stripe));
        for (int i=0;i<18;++i)
            p.drawEllipse(QPointF(-31+8*(i%6)+3*(i/6),-12+8*(i/6)),2.,2.);
    }
    p.setPen(QPen(QColor(255,255,235,136),2.2));
    p.setBrush(Qt::NoBrush);
    QPainterPath glint;
    glint.moveTo(-24,-depth*.5);
    glint.quadTo(2,-depth*1.13,26,-depth*.56);
    p.drawPath(glint);
    p.restore();
    p.setPen(QPen(QColor(46,27,61,144),1.6));
    p.drawArc(QRectF(35,0,17,8),200*16,125*16);
    eye(p,31,-6,7.8);
    p.translate(11,5);
    p.rotate(14*beat);
    QPainterPath wing;
    wing.moveTo(0,0);
    wing.quadTo(-13,-7,-30,6);
    wing.quadTo(-20,17,0,0);
    p.fillPath(wing,QColor(c.fin));
    p.setPen(QPen(QColor(255,255,190,150),1.2));
    for(int j=0;j<3;j++) p.drawLine(0,0,-25,j*3+2);
    p.restore();
}

inline void crab(QPainter &p, double t) {
    const QColor coral("#ff5b40"), gold("#ff9c42"), dark("#98273b");
    p.save();
    p.translate(0,-17+1.8*std::sin(10*t));
    for (int sign : {-1,1}) {
        p.save();
        p.scale(sign,1);
        p.setPen(QPen(coral,4,Qt::SolidLine,Qt::RoundCap));
        for (int j=0;j<3;j++) {
            double a = std::sin(t*9+j*2+sign);
            QPointF knee(22+j*6+2*a,5-j*3);
            p.drawLine(QPointF(15,3),knee);
            p.drawLine(knee,QPointF(26+j*8+4*a,16-4*std::max(0.,a)));
        }
        double wave = 5*std::sin(t*4+sign);
        p.drawLine(QPointF(17,0),QPointF(36,-15+wave));
        p.translate(38,-17+wave);
        p.rotate(-14+2.4*wave);
        p.setBrush(coral);
        p.setPen(Qt::NoPen);
        p.drawPie(QRectF(-12,-11,24,23),126*16,int(292+wave*6)*16);
        p.setPen(QPen(gold,2));
        p.drawArc(QRectF(-10,-8,19,16),145*16,100*16);
        p.restore();
        p.setPen(QPen(coral,6));
        p.drawLine(10*sign,-7,12*sign,-21);
        eye(p,12*sign,-21,7);
    }
    QLinearGradient shell(0,-14,0,15);
    shell.setColorAt(0,gold); shell.setColorAt(.55,coral); shell.setColorAt(1,dark);
    p.setBrush(shell);
    p.drawEllipse(QPointF(),24,14);
    p.setPen(QPen(dark,2));
    p.drawArc(QRectF(-7,-8,14,13),197*16,146*16);
    p.restore();
}

// The survivor from Fake virus, still in pixel art, now paddling through
// the tank. The tube and mouthpiece turn with the head. The fins kick in
// opposite phases below the striped swim ring.
inline void snorkeller(QPainter &p, double t) {
    const QColor ink("#0d1831"), gold("#ffb61f"), red("#ff493c");
    const double kick = std::sin(9*t);
    p.save();
    p.rotate(5*std::sin(3*t));
    for(int side:{-1,1}) {
        p.save();
        p.translate(18*side,36);
        p.rotate(side*20+kick*32);
        p.setPen(QPen(ink,3));
        p.setBrush(gold);
        p.drawPolygon(QPolygonF{{-6,0},{6,0},{13,26},{-13,26}});
        p.setPen(QPen(QColor("#fff4a8"),3));
        p.drawLine(0,7,0,22);
        p.restore();
    }
    p.setPen(QPen(ink,4));
    p.setBrush(gold);
    p.drawEllipse(QPointF(0,24),59,16);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    const auto sprite = bug_art::beetle(0,int(9*t)%3-1,false,t<17.6 ? 1 : 0,
                                         t>18.32 && t<18.54 ? 2 : 0);
    p.drawImage(QRectF(-56,-53,112,98),sprite);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(ink,14,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
    QPainterPath tube;
    tube.moveTo(0,23);
    tube.cubicTo(62,42,41,-15,54,-61);
    tube.lineTo(62,-76);
    p.drawPath(tube);
    p.setPen(QPen(gold,8,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
    p.drawPath(tube);
    p.setPen(QPen(red,11));
    p.drawLine(59,-72,63,-80);
    p.setPen(QPen(Qt::white,3));
    p.drawLine(53,-65,63,-60);
    p.setPen(QPen(ink,4));
    p.setBrush(QColor(15,192,248,39));
    p.drawRoundedRect(QRectF(-36,-22,72,43),15,15);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(QColor("#5bfbff"),3));
    p.drawRoundedRect(QRectF(-33,-19,66,37),12,12);
    p.setPen(QPen(QColor(255,255,255,195),3));
    p.drawLine(-22,-8,-16,-15);
    p.drawLine(-15,-8,-9,-15);
    p.setPen(QPen(ink,6));
    p.drawLine(-6,24,8,24);
    p.setPen(QPen(ink,20,Qt::SolidLine,Qt::RoundCap));
    p.drawArc(QRectF(-52,12,104,29),187*16,166*16);
    p.setPen(QPen(red,15,Qt::SolidLine,Qt::RoundCap));
    p.drawArc(QRectF(-52,12,104,29),187*16,166*16);
    p.setPen(QPen(QColor("#fff8df"),15));
    for(int a:{208,270,332}) p.drawArc(QRectF(-52,12,104,29),(a-8)*16,16*16);
    p.restore();
}

inline void garden(QPainter &p, double w, double h, double t) {
    p.save();
    p.translate(0,h);
    const QColor greens[] = {QColor("#084c64"),QColor("#118989"),QColor("#32c89b"),QColor("#87e8a2")};
    for (int side : {-1,1}) {
        p.save();
        if(side<0) { p.translate(w,0); p.scale(-1,1); }
        double span = std::min(w*.26,336.);
        for (int i=0; i<54; i++) {
            double u = seed(i+91*side);
            double x = u*span;
            double height = (1-u*.79)*(65+seed(i+149)*211)*(side==1 ? 1 : .78);
            double lean = std::sin(1.53*t+u*6+side)*height*.14+32*std::sin(i);
            int layer = i%3;
            QPainterPath blade;
            blade.moveTo(x-10,4);
            blade.cubicTo(x+24,-height*.36,x-29+lean,-height*.66,x+lean,-height);
            blade.cubicTo(x-5+lean,-height*.62,x+42,-height*.26,x+10,5);
            QLinearGradient gradient(x,0,x,-height);
            gradient.setColorAt(0,greens[0]);
            gradient.setColorAt(.76,greens[layer]);
            gradient.setColorAt(1,greens[layer+1]);
            p.fillPath(blade,gradient);
        }
        // Branching sea fans between the grasses.
        p.save();
        p.translate(span*.44,3);
        p.rotate(2.5*std::sin(t));
        for(int stem=0;stem<5;stem++) {
            p.save();
            p.rotate((stem-2)*20);
            double length = 82+32*seed(stem);
            p.setPen(QPen(QColor("#e04c6e"),8,Qt::SolidLine,Qt::RoundCap));
            p.drawLine(QPointF(0,0),QPointF(0,-length));
            for(int branch=0;branch<6;branch++){
                double y = -length*(.35+.107*branch);
                double dx = (branch%2 ? 1 : -1)*(9+9*seed(branch));
                p.setPen(QPen(QColor("#ff806d"),5,Qt::SolidLine,Qt::RoundCap));
                p.drawLine(QPointF(0,y),QPointF(dx,y-13));
                p.setPen(QPen(QColor("#ffba87"),4,Qt::SolidLine,Qt::RoundCap));
                p.drawLine(QPointF(dx,y-13),QPointF(dx,y-21));
            }
            p.restore();
        }
        p.restore();
        p.setPen(Qt::NoPen);
        for(int i=0;i<37;++i) {
            double r = 6+21*seed(i+7);
            p.setBrush(i%2 ? QColor("#163d61") : QColor("#0c2b4e"));
            p.drawEllipse(QPointF(seed(i)*span*1.06,4),r*1.35,r);
        }
        p.restore();
    }
    p.restore();
}
} // namespace aquarium
#endif
