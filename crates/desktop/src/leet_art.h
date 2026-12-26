#ifndef LINXTERM_LEET_ART_H
#define LINXTERM_LEET_ART_H

#include "bug_art.h"

// All artwork is drawn in a 760 x 740 space with the typist at x = 0.
namespace leet_art {
using bug_art::ease;
using bug_art::label;

inline void glow(QPainter &p, QPointF center, double radius, QColor color) {
    QRadialGradient g(center, radius);
    g.setColorAt(0, color);
    color.setAlpha(0);
    g.setColorAt(1, color);
    p.setPen(Qt::NoPen);
    p.setBrush(g);
    p.drawEllipse(center, radius, radius);
}

inline void line(QPainter &p, QColor color, double width) {
    p.setPen(QPen(color, width, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(Qt::NoBrush);
}

inline void mask(QPainter &p, double t, double look, double surprise) {
    const QColor ink(11,15,29);
    const double proud = ease(12.4,13.4,t) - ease(14.2,14.75,t);
    const double blink = std::max({ease(10.4,10.47,t)-ease(10.47,10.56,t),
                                   ease(14.38,14.49,t)-ease(14.7,14.82,t),
                                   ease(18.56,18.62,t)-ease(18.64,18.73,t)});
    QPainterPath face;
    face.moveTo(0,-122);
    face.cubicTo(78,-122,120,-93,114,-27);
    face.cubicTo(108,34,91,68,38,117);
    face.quadTo(0,152,-38,117);
    face.cubicTo(-91,68,-108,34,-114,-27);
    face.cubicTo(-120,-93,-78,-122,0,-122);
    QLinearGradient porcelain(-104,-40,106,42);
    porcelain.setColorAt(0,QColor(94,229,186));
    porcelain.setColorAt(.19,QColor(225,248,222));
    porcelain.setColorAt(.46,QColor(255,247,212));
    porcelain.setColorAt(.72,QColor(234,216,193));
    porcelain.setColorAt(1,QColor(124,133,166));
    p.setPen(QPen(ink,5));
    p.setBrush(porcelain);
    p.drawPath(face);
    p.save();
    p.setClipPath(face,Qt::IntersectClip);
    for(int side:{-1,1}) {
        p.save();
        p.scale(side,1);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(27,38,57,57));
        p.drawPolygon(QPolygonF{{66,50},{104,-12},{101,47},{12,137},{38,86}});
        p.drawPolygon(QPolygonF{{22,-12},{88,-38},{102,-16},{51,16}});
        p.setBrush(QColor(255,255,247,95));
        p.drawPolygon(QPolygonF{{25,12},{79,-4},{57,28},{39,37}});
        p.drawPolygon(QPolygonF{{2,-112},{82,-93},{99,-66},{60,-81}});
        glow(p,{74,23},32,QColor(244,98,74,178));
        line(p,QColor(121,70,66,145),2);
        p.drawArc(QRectF(46,0,44,46),195*16,89*16);
        // Arched eyebrows move separately from the eye openings.
        p.translate(0, -surprise*10 + (side==1?-6*proud:0));
        QPainterPath brow;
        brow.moveTo(12,-43);
        brow.cubicTo(50,-47,70,-97,97,-48);
        brow.cubicTo(64,-75,53,-21,12,-43);
        p.fillPath(brow,ink);
        p.restore();
        p.save();
        p.scale(side,1);
        QPainterPath eye;
        eye.moveTo(20,-16);
        eye.cubicTo(29,-37,56,-40,83,-26);
        eye.cubicTo(61,-4,39,-5,20,-16);
        p.fillPath(eye,ink);
        p.save();
        p.setClipPath(eye,Qt::IntersectClip);
        p.setPen(Qt::NoPen);
        const QPointF pupil(48+side*look*13, -18+4*(1-proud)-5*surprise);
        p.setBrush(QColor(212,255,236));
        p.drawEllipse(pupil,9.+4*surprise,(8.+4*surprise)*(1-blink));
        p.setBrush(ink);
        p.drawEllipse(pupil+QPointF(side*look*3,1),4.-surprise,5.-surprise);
        p.restore();
        line(p,QColor(255,255,255,160),2);
        p.drawLine(QPointF(31,-6),QPointF(52,-3));
        QPainterPath whisker;
        whisker.moveTo(0,50);
        whisker.cubicTo(19,28,62,87,76,32);
        whisker.cubicTo(71,85,30,55,16,64);
        whisker.quadTo(2,67,0,50);
        p.fillPath(whisker,ink);
        p.restore();
    }
    p.setPen(Qt::NoPen);
    p.setBrush(QColor(124,84,72,145));
    p.drawPolygon(QPolygonF{{0,-32},{15,20},{26,29},{0,39},{-23,28},{-7,20}});
    p.setBrush(QColor(255,251,220));
    p.drawPolygon(QPolygonF{{-1,-37},{6,24},{0,32},{-18,25}});
    p.setBrush(ink);
    p.drawPolygon(QPolygonF{{-16,30},{-8,29},{-4,35}});
    p.drawPolygon(QPolygonF{{16,30},{8,29},{4,35}});
    QPainterPath smile;
    smile.moveTo(-51,66);
    smile.quadTo(0,94,51,66);
    smile.quadTo(0,106,-51,66);
    p.fillPath(smile,ink);
    QPainterPath beard;
    beard.moveTo(-14,93);
    beard.quadTo(0,99,14,93);
    beard.lineTo(8,113);
    beard.lineTo(0,138);
    beard.lineTo(-8,113);
    p.fillPath(beard,ink);
    p.restore();
}

inline void hood(QPainter &p, double t, double look, double surprise) {
    QPainterPath hood;
    hood.moveTo(0,-183);
    hood.cubicTo(129,-172,133,-111,176,1);
    hood.cubicTo(212,101,147,137,86,167);
    hood.lineTo(0,193);
    hood.lineTo(-95,165);
    hood.cubicTo(-171,118,-200,98,-168,-12);
    hood.cubicTo(-137,-114,-116,-161,0,-183);
    QLinearGradient fabric(-184,-40,174,42);
    fabric.setColorAt(0,QColor(13,114,104));
    fabric.setColorAt(.19,QColor(36,53,68));
    fabric.setColorAt(.57,QColor(17,23,41));
    fabric.setColorAt(.91,QColor(32,32,61));
    fabric.setColorAt(1,QColor(103,76,143));
    p.setPen(QPen(QColor(5,12,24),8));
    p.setBrush(fabric);
    p.drawPath(hood);
    line(p,QColor(110,245,194),2);
    p.drawPath(hood);
    for(int side:{-1,1}) {
        p.save();
        p.scale(side,1);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(3,12,27,182));
        p.drawPolygon(QPolygonF{{28,-162},{106,-113},{157,-8},{113,-77}});
        p.drawPolygon(QPolygonF{{116,64},{178,11},{156,84},{75,155}});
        p.setBrush(side<0?QColor(79,255,204,120):QColor(168,142,255,115));
        p.drawPolygon(QPolygonF{{136,-80},{174,20},{153,-8}});
        p.drawPolygon(QPolygonF{{31,-170},{96,-143},{104,-129}});
        p.restore();
    }
    QPainterPath opening;
    opening.moveTo(0,-135);
    opening.cubicTo(113,-129,136,-53,143,39);
    opening.quadTo(140,116,0,174);
    opening.quadTo(-155,114,-138,18);
    opening.cubicTo(-122,-69,-97,-124,0,-135);
    p.setBrush(QColor(4,8,19));
    p.setPen(QPen(QColor(50,78,87),6));
    p.drawPath(opening);
    p.translate(look*13,0);
    p.scale(1-.065*std::abs(look),1);
    mask(p,t,look,surprise);
}

inline void sweatshirt(QPainter &p,double t) {
    for(int side:{-1,1}){
        p.save();
        p.scale(side,1);
        QPainterPath torso;
        torso.moveTo(-1,402);
        torso.lineTo(126,410);
        torso.cubicTo(228,413,289,451,318,583);
        torso.quadTo(327,647,216,644);
        torso.lineTo(-1,632);
        torso.closeSubpath();
        QLinearGradient cloth(250,425,187,595);
        cloth.setColorAt(0,QColor(65,78,100));
        cloth.setColorAt(.44,QColor(26,33,56));
        cloth.setColorAt(1,QColor(8,12,24));
        p.setPen(QPen(QColor(6,14,24),8));
        p.setBrush(cloth);
        p.drawPath(torso);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(9,16,29));
        p.drawPolygon(QPolygonF{{28,490},{208,432},{145,476},{78,485}});
        p.drawPolygon(QPolygonF{{198,480},{299,558},{181,524}});
        p.setBrush(side<0?QColor(34,243,164):QColor(153,126,255));
        p.drawPolygon(QPolygonF{{167,417},{246,446},{283,493},{226,444}});
        p.setBrush(QColor(10,16,32));
        p.setPen(QPen(QColor(116,159,157),3));
        p.drawEllipse(QPointF(82,458),6,6);
        QPainterPath tie;
        tie.moveTo(82,458);
        const double end=84+7*sin(5*t+side);
        tie.quadTo(66,482,end,529+side*12);
        line(p,QColor(137,163,168),4);
        p.drawPath(tie);
        line(p,QColor(59,253,172),6);
        p.drawLine(QPointF(end,529+side*12),QPointF(end+2,541+side*12));
        p.restore();
    }
}

// The keyboard and two key legends are part of the illustration. They
// never receive input or post keyboard events to the application.
inline void keycap(QPainter &p, QRectF box, QString name, bool pressed, bool accent) {
    const QColor shade = pressed ? QColor(255,158,72) : QColor(92,255,170);
    if(pressed)box.translate(0,4);
    p.setPen(Qt::NoPen);
    p.setBrush(QColor(4,10,20));
    p.drawRoundedRect(box.translated(0,5),4,4);
    p.setPen(QPen(accent ? shade : QColor(75,116,130),1.6));
    p.setBrush(pressed ? shade : QColor(27,44,59));
    p.drawRoundedRect(box,4,4);
    label(p,box.adjusted(3,-2,-3,1),int(box.height()*.79),
          pressed?QColor(36,22,35):accent?shade:QColor(178,227,213),name);
}

inline void laptop(QPainter &p, double t, double closed) {
    p.setPen(QPen(QColor(4,11,18),6));
    QLinearGradient metal(0,539,0,701);
    metal.setColorAt(0,QColor(56,89,108));
    metal.setColorAt(1,QColor(15,24,41));
    p.setBrush(metal);
    p.drawPolygon(QPolygonF{{-218,549},{218,549},{267,680},{260,700},{-260,700},{-267,680}});
    line(p,QColor(95,140,161),3);
    p.drawLine(-262,681,262,681);
    line(p,QColor(101,255,172),3);
    p.drawLine(-52,690,52,690);
    const QString rows[]={ "1234567890", "QWERTYUIOP", "ASDFGHJKL;" };
    for(int r=0;r<3;r++){
        double step=41+r*2;
        for(int i=0;i<10;i++){
            const bool tap=t>8.9 && t<12.4 && int(t*14)%30==(i*7+r*11)%30;
            keycap(p,{(i-5)*step+2,557.+25*r,step-4,19},rows[r].mid(i,1),tap,tap);
        }
    }
    const bool ctrl=t>=14.85 && t<16.1, z=t>=15.25 && t<16.1;
    keycap(p,{-235,635,82,31},"Ctrl",ctrl,true);
    keycap(p,{-146,635,46,31},"Z",z,true);
    keycap(p,{-94,635,45,31},"X",false,false);
    keycap(p,{-42,635,160,31},"",false,false);
    keycap(p,{125,635,42,31},"<",false,false);
    keycap(p,{173,635,58,31},">",false,false);
    // The lid rotates past edge-on, then covers the keys.
    const double y=549-67*cos(closed*3.14159265)+64*ease(.5,1,closed);
    const double w=222+41*closed;
    p.setPen(QPen(QColor(6,12,23),7));
    p.setBrush(closed<.5?QColor(4,22,27):QColor(38,53,76));
    p.drawPolygon(QPolygonF{{-219,550},{219,550},{w,y},{-w,y}});
    if(closed<.44) {
        p.save();
        p.translate(0,549);
        p.scale(1,(549-y)/67.);
        line(p,QColor(63,142,130),2);
        p.drawRoundedRect(QRectF(-215,-62,430,56),4,4);
        const QString log = t>=15.25 ? "Ctrl + Z" : t>=14.85 ? "Ctrl + _" :
                           t>=12.36 ? QString("1'M 1N!").left(1+int((t-12.36)*8)) :
                           QString("> 11nX73rm  //  1337").left(std::max(0,int((t-8.96)*6)));
        label(p,{-198,-64,396,59},31,t>=14.85 ? QColor(255,182,80) : QColor(105,255,171),
              t>=17.7 ? "> _" : log + (t<12.36 && int(t*5)%2?"_":""));
        p.restore();
    } else if(closed>.68) {
        line(p,QColor(116,147,168),3);
        p.drawLine(QPointF(-w+4,y-4),QPointF(w-4,y-4));
        label(p,{-46,548,92,y-548},32,QColor(142,255,227),">_");
    }
}

inline void glove(QPainter &p,int side,double t,double slip,double retreat) {
    const bool left=side==-1;
    const double speed = t<12.36 ? 30 : 18;
    const double active = ease(8.85,9,t)-ease(13.03,13.2,t);
    const double x=118+active*28*sin(t*7+side)+(left?42:37)*slip+122*retreat;
    const double y=530+active*6*cos(9*t+side)+(left?48:-27)*slip-21*retreat;
    p.save();
    p.scale(side,1);
    line(p,QColor(7,12,24),80);
    p.drawLine(QPointF(272,578),QPointF(x+23,y+13));
    line(p,QColor(36,53,74),61);
    p.drawLine(QPointF(272,578),QPointF(x+23,y+13));
    line(p,QColor(75,107,124),4);
    p.drawLine(QPointF(284,562),QPointF(x+24,y-6));
    p.translate(x,y);
    QLinearGradient leather(0,-8,0,73);
    leather.setColorAt(0,QColor(48,72,90));
    leather.setColorAt(.45,QColor(22,32,48));
    leather.setColorAt(1,QColor(6,14,29));
    p.setBrush(leather);
    p.setPen(QPen(QColor(4,12,23),4));
    p.drawRoundedRect(QRectF(-46,-10,103,67),27,27);
    for(int i=0;i<4;i++){
        const double u=(i-1.5)*22;
        const double down=active*std::max(0.,sin(speed*t+1.7*i+side*2));
        double height=52-std::abs(u)*.3+down*27;
        if(left && i==3)height+=33*(ease(14.74,14.85,t)-ease(16.08,16.27,t));
        if(left && i==0)height+=33*(ease(15.13,15.25,t)-ease(16.08,16.27,t));
        p.setPen(QPen(QColor(4,12,23),3));
        p.setBrush(leather);
        p.drawRoundedRect(QRectF(u-11,15,22,height-10),10,10);
        line(p,QColor(86,129,136),2.5);
        p.drawLine(QPointF(u-6,25),QPointF(u+5,24));
        line(p,QColor(81,251,182),2.5);
        p.drawLine(QPointF(u-4,height-3),QPointF(u+4,height-3));
    }
    p.restore();
}

inline void caption(QPainter &p, double t) {
    const bool undo = t>=14.7;
    const double show = undo ? ease(14.7,14.85,t)-ease(17.1,17.6,t)
                             : ease(12.15,12.4,t)-ease(14.26,14.55,t);
    if(show<=0)return;
    p.save();
    p.translate(0,62);
    p.scale(show,show);
    p.rotate(undo ? 2 : -3);
    if(undo) {
        glow(p,{0,0},206,QColor(255,122,40,112));
        keycap(p,{-184,-44,187,86},"Ctrl",t>=14.85,true);
        label(p,{5,-48,74,91},61,QColor(255,254,245),"+");
        keycap(p,{87,-44,97,86},"Z",t>=15.25,true);
    } else {
        const QColor mint(112,255,170);
        p.setBrush(mint);
        p.setPen(QPen(QColor(7,21,32),7));
        p.drawRoundedRect(QRectF(-188,-47,376,89),10,10);
        p.setPen(Qt::NoPen);
        p.drawPolygon(QPolygonF{{98,34},{151,35},{130,69}});
        label(p,{-174,-48,348,89},67,QColor(7,21,32),
              QString("1'M 1N!").left(std::max(0,1+int((t-12.36)*8))));
    }
    p.restore();
}

inline void typist(QPainter &p,double t,double height) {
    const double rise=ease(7.65,9.05,t), exit=ease(20.26,21.73,t);
    if(rise<=0 || exit>=1)return;
    const double slip=ease(14.31,14.85,t)-ease(16.08,16.37,t);
    const double surprise=ease(15.25,15.46,t)-ease(17.5,18.3,t);
    const double retreat=ease(16.1,16.46,t);
    const double look=ease(17.02,17.32,t)-2*ease(17.93,18.23,t)+ease(18.83,19.14,t);
    const double closed=ease(19.32,19.94,t);
    p.save();
    p.translate(-25*slip+240*exit*exit,(height+30)*(1-rise+exit));
    glow(p,{0,374},377,QColor(24,255,155,91));
    p.setBrush(QColor(0,7,18,121));
    p.drawEllipse(QRectF(-341,630,682,95));
    sweatshirt(p,t);
    p.save();
    p.translate(22*look-19*slip,305+4*sin(4*t)+19*slip-26*surprise+20*closed);
    p.rotate(-6*look-11*slip+3*sin(t*4)+9*closed);
    hood(p,t,look,surprise);
    p.restore();
    laptop(p,t,closed);
    for(int side:{-1,1})glove(p,side,t,slip,retreat);
    if(surprise>0){
        for(int i=-1;i<=1;i++){
            line(p,QColor(252,182,79),8*surprise);
            p.drawLine(QPointF(177+14*i,167+12*i),QPointF(225+45*i,98+38*i));
        }
    }
    caption(p,t);
    p.restore();
}
}
#endif
