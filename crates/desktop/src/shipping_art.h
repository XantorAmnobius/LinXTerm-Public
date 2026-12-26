#ifndef LINXTERM_SHIPPING_ART_H
#define LINXTERM_SHIPPING_ART_H

#include "support_art.h"

// The near edge of the carton is at y = 421, centred on x = 0.
namespace shipping_art {
using bug_art::ease;
using bug_art::seed;
inline const QColor ink(31,26,35), kraft(101,54,30), paper(255,246,217);

using support_art::line;
using support_art::face;
using support_art::plate;
using support_art::blend;
using support_art::lettering;
using support_art::halo;

// Cache the warehouse, racks, lights and fixed parts of the conveyor.
inline void warehouse(QPainter &p,double w,double h) {
    const double top=(810-h)/2,bottom=top+h;
    plate(p,{-w/2,top,w,h},blend(top,610,QColor(10,23,43),QColor(46,84,101)));
    halo(p,{0,340},598,QColor(68,199,191,94));
    for(double x=-w/2;x<w/2;x+=46){
        plate(p,{x,top,2,h},QColor(0,8,28,41));
        plate(p,{x+2,top,2,h},QColor(152,213,228,11));
    }
    for(int side:{-1,1}){
        p.save();
        p.scale(side,1);
        for(int row=0;row<3;row++){
            double y=302+row*144;
            for(int i=0;436+i*115<w/2;i++){
                double x=436+115*i,bh=64+58*seed(row*16+i);
                plate(p,{x,y-bh,103,bh},blend(y-bh,y,QColor(77,80,81),QColor(30,40,60)),3);
                plate(p,{x+41,y-bh,22,31},QColor(189,149,99,67));
                plate(p,{x+11,y-43,33,29},QColor(183,201,191,49));
                line(p,QColor(8,25,38,98),3);
                for(int j=0;j<3;j++)p.drawLine(QPointF(x+17,y-36+6*j),QPointF(x+36,y-36+6*j));
            }
            plate(p,{410,y,w*.5,12},QColor(14,26,49));
            plate(p,{410,y,w*.5,3},QColor(61,101,126));
        }
        plate(p,{406,top,21,h},QColor(12,30,51));
        plate(p,{408,top,4,h},QColor(60,101,115));
        for(int y=13;y<575;y+=34)plate(p,{415.,double(y),6,12},QColor(6,17,35),3);
        face(p,{{259,70},{414,70},{660,596},{-67,596}},QColor(255,233,152,13));
        plate(p,{335,top,7,62-top},QColor(5,13,29));
        plate(p,{242,43,187,33},QColor(8,18,38),6);
        plate(p,{252,67,166,11},QColor(255,244,190),5);
        halo(p,{340,74},121,QColor(255,221,122,61));
        p.restore();
    }
    QRadialGradient vignette(0,368,w*.68);
    vignette.setColorAt(.36,QColor(5,15,29,0));
    vignette.setColorAt(.99,QColor(4,8,25,214));
    plate(p,{-w/2,top,w,h},vignette);
    plate(p,{-w/2,592,w,bottom-592},QColor(15,28,44));
    plate(p,{-w/2,595,w,124},blend(595,719,QColor(28,48,66),QColor(71,107,123)));
    plate(p,{-w/2,718,w,6},QColor(115,146,150));
    plate(p,{-w/2,727,w,42},blend(727,769,QColor(45,67,85),QColor(20,32,54)));
    plate(p,{-w/2,771,w,14},QColor(250,174,46));
    for(double x=-w/2+20;x<w/2;x+=44)
        face(p,{{x,771},{x+17,771},{x+3,785},{x-14,785}},ink);
    for(double x=-w/2+35;x<w/2;x+=100){
        plate(p,{x,740,12,12},QColor(7,16,34),6);
        plate(p,{x+2,741,8,8},QColor(94,117,127),4);
    }
}

inline void belt(QPainter &p,double w,double t) {
    const double travel=std::fmod((w*.5+520)*(ease(1.76,3.25,t)+ease(20.82,22.48,t)),82.);
    for(double x=-w*.64+travel-82;x<w*.64;x+=82){
        line(p,QColor(8,20,38),7);
        p.drawLine(QPointF(x*.88,598),QPointF(x*1.12,715));
        line(p,QColor(118,152,160),2);
        p.drawLine(QPointF(x*.88+5,598),QPointF(x*1.12+6,715));
    }
    for(int side:{-1,1}){
        const double x=side*std::min(489.,w*.418);
        plate(p,{x-48,546,96,49},QColor(11,22,39),8);
        for(int i=-1;i<=1;i++){
            const bool waiting=t<16.42;
            const bool on=waiting ? int(t*5)%3==i+1 : true;
            const auto lit=waiting?QColor(255,187,55):QColor(109,255,156);
            plate(p,{x+i*27-8,562,16,16},on?lit:QColor(46,63,78),8);
            if(on)halo(p,{x+i*27,570},23,QColor(lit.red(),lit.green(),lit.blue(),112));
        }
    }
}

inline QImage cartonFront(const QString &title) {
    QImage image(1200,520,QImage::Format_RGB32);
    QPainter p(&image);
    p.scale(2,2);
    p.setRenderHint(QPainter::Antialiasing);
    plate(p,{0,0,600,260},blend(0,260,QColor(240,177,99),QColor(197,122,59)));
    for(int i=0;i<4850;i++)
        p.fillRect(QRectF(seed(i+43)*600,seed(i+5299)*260,seed(i+858)*5+.5,.8),
                   i%2?QColor(255,238,186,60):QColor(88,35,13,43));
    for(double x:{4.,588.}){
        plate(p,{x,0,8,260},QColor(89,38,15,27));
        plate(p,{x+1,0,2,260},QColor(255,221,154,131));
    }
    for(double x:{45.,75.}){
        face(p,{{x-12,50},{x,31},{x+12,50}},kraft);
        plate(p,{x-4,49,8,25},kraft);
    }
    plate(p,{29,78,62,5},kraft);
    line(p,kraft,3);
    p.drawRoundedRect(21,21,78,72,6,6);
    face(p,{{42,123},{78,123},{76,148},{60,159},{44,148}},kraft);
    line(p,kraft,4);
    p.drawLine(60,155,60,177);
    p.drawLine(44,178,76,178);
    p.drawRoundedRect(21,114,78,73,6,6);
    line(p,QColor(236,167,92),2.5);
    p.drawPolyline(QPolygonF{{62,121},{55,136},{64,136},{57,151}});
    lettering(p,{16,201,90,32},"FRAGILE",19,kraft);
    plate(p,{120,21,371,225},QColor(91,44,18,89),6);
    plate(p,{118,17,371,225},paper,5);
    plate(p,{129,27,349,34},ink,3);
    bug_art::label(p,{139,28,329,31},17,paper,"LINXTERM  /  IT SUPPORT");
    lettering(p,{125,60,357,46},title,31,ink);
    for(int x=137;x<472;x+=11)plate(p,{double(x),106,6,1.5},QColor(170,138,97));
    face(p,{{463,242},{489,216},{489,242}},QColor(197,126,67));
    face(p,{{463,242},{489,216},{462,215}},QColor(230,218,183));
    p.translate(546,131);
    p.rotate(-90);
    plate(p,{-108,-35,216,70},QColor(250,232,191),3);
    for(int x=-95;x<94;){
        const double width=1+int(seed(x+599)*4);
        plate(p,{double(x),-27,width,35},ink);
        x+=int(width)+2+int(seed(x+73)*3);
    }
    bug_art::label(p,{-96,7,192,28},15,ink,"LXT   /   01");
    p.end();
    return image;
}

inline QImage impression() {
    QImage image(656,222,QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.scale(2,2);
    p.setRenderHint(QPainter::Antialiasing);
    const QColor red(191,42,34);
    line(p,red,5);
    p.drawRoundedRect(4,4,320,103,8,8);
    line(p,red,1);
    p.drawRoundedRect(10,10,308,91,3,3);
    lettering(p,{24,7,280,39},"SHIP TO",33,red);
    for(double x:{21.,239.})plate(p,{x,25,65,4},red);
    lettering(p,{15,38,298,62},"PRODUCTION",48,red);
    p.setCompositionMode(QPainter::CompositionMode_DestinationOut);
    for(int i=0;i<1880;i++)
        p.fillRect(QRectF(328*seed(i),111*seed(i+2481),.3+seed(5*i)*2,1.1),QColor(0,0,0,97+i%120));
    p.end();
    return image;
}

inline void pop(QPainter &p,QPointF at,double t,double start,double sign) {
    const double a=(t-start)/.45;
    if(a<0 || a>=1)return;
    p.save();
    p.translate(at);
    p.scale(sign,1);
    p.setOpacity(1-a*a);
    for(int i=0;i<4;i++){
        p.rotate(-29);
        line(p,i%2?paper:QColor(255,189,50),8-5*a);
        p.drawLine(QPointF(44+a*38,0),QPointF(58+69*a+13*(i%2),0));
    }
    p.restore();
}

// Feet at the local origin. The hat lags behind the beetle on takeoff.
inline void porter(QPainter &p,double t,int look,double squash,double flight,bool startle) {
    const bool sweating=t>7.1 && t<14;
    const bool blink=squash>.56 || (std::fmod(t,3.8)<.11 && !startle);
    const double stride=std::sin(t*39);
    p.save();
    p.scale(1+.14*squash,1-.28*squash);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    p.drawImage(QRectF(-80,-137,160,140),
                bug_art::beetle(0,int(t*12)%3-1,startle,look,blink?3:0));
    for(int side:{-1,1}){
        p.save();
        p.scale(side,1);
        // Safety boots and white work gloves.
        const double lift=std::max(0.,stride*side)*8;
        plate(p,{17,-18-lift,37,21},ink,8);
        plate(p,{20,-14-lift,31,10},QColor(248,164,32),4);
        const double wave=side>0 ? (ease(18.2,18.55,t)-ease(19.82,20.14,t)) : 0;
        p.translate(67+flight*14+wave*(12+9*std::sin(17*t)),-20+13*squash-78*flight+3*side*stride-71*wave);
        p.rotate(side*12-39*flight);
        plate(p,{-19,-18,39,35},ink,13);
        plate(p,{-15,-14,31,26},paper,10);
        plate(p,{-18,-10,12,14},paper,6);
        line(p,QColor(161,128,97),2);
        for(double x:{1.,7.})p.drawLine(QPointF(x,11),QPointF(x,4));
        p.restore();
    }
    p.save();
    p.translate(0,-24*flight);
    p.rotate(-look*6+flight*12+2*stride);
    p.setPen(QPen(ink,5));
    p.setBrush(blend(-166,-92,QColor(255,231,89),QColor(242,134,22)));
    p.drawChord(QRectF(-62,-162,124,117),0,180*16);
    plate(p,{-15,-166,30,55},ink,8);
    plate(p,{-11,-163,22,49},QColor(255,187,31),6);
    plate(p,{-6,-158,6,37},QColor(255,238,130),3);
    line(p,QColor(255,249,161),5);
    p.drawArc(QRectF(-51,-153,100,105),119*16,39*16);
    plate(p,{-74,-117,148,23},ink,10);
    plate(p,{-70,-113,140,14},QColor(246,158,27),7);
    plate(p,{-67,-112,129,5},QColor(255,223,75),3);
    p.restore();
    if(sweating){
        for(int i=0;i<3;i++){
            double a=std::fmod(t*1.7+i/3.,1.);
            p.save();
            p.translate((look<0?1:-1)*(65+43*a),-109+103*a*a);
            p.rotate(34*look);
            p.setOpacity(1-a);
            face(p,{{-6,0},{0,-16},{7,0},{5,6},{-4,6}},QColor(90,225,255),ink);
            p.restore();
        }
    }
    p.restore();
}

inline void flap(QPainter &p,int side,double amount) {
    p.save();
    p.scale(side,1);
    // Project the free edge of each flap as it pivots about the sloping rim.
    const double angle=.25+amount*2.89;
    const double dx=202*std::cos(angle),dy=-167*std::sin(angle);
    auto corrugation=blend(279+dy,420,QColor(252,195,123),QColor(181,103,44));
    face(p,{{258,308},{258+dx,308+dy},{300+dx,421+dy},{300,421}},corrugation,kraft,3);
    line(p,QColor(255,220,155),4);
    p.drawLine(QPointF(259+dx,310+dy),QPointF(299+dx,420+dy));
    line(p,QColor(148,74,28),4);
    p.drawLine(QPointF(300+dx,423+dy),QPointF(300,423));
    p.restore();
}

inline void cartonBack(QPainter &p,double close) {
    // Inside faces remain visible around the folding window.
    face(p,{{-258,308},{258,308},{300,421},{-300,421}},
         blend(308,421,QColor(111,54,24),QColor(48,23,22)),kraft,4);
    for(int side:{-1,1}){
        p.save();
        p.scale(side,1);
        face(p,{{258,308},{226,421},{300,421}},QColor(149,79,35));
        p.restore();
    }
    double y=308-89*std::sin(.93+close*2.95);
    double x=270+18*close;
    face(p,{{-258,308},{-x,y},{x,y},{258,308}},
         blend(y,308,QColor(241,174,93),QColor(171,97,45)),kraft,3);
    line(p,QColor(255,210,132),3);
    p.drawLine(QPointF(-x+2,y+1),QPointF(x-2,y+1));
}

inline void cartonNear(QPainter &p,double close,const QImage &print) {
    p.drawImage(QRectF(-300,421,600,260),print);
    line(p,kraft,4);
    p.drawRoundedRect(QRectF(-300,421,600,260),3,3);
    // This flap swings up from the front edge. The label stays readable.
    double y=421-62-52*std::sin(close*3.14159);
    double x=337-close*51;
    face(p,{{-300,421},{-x,y},{x,y},{300,421}},
         blend(y,421,QColor(255,210,142),QColor(229,156,75)),kraft,3);
    line(p,QColor(255,224,166),3);
    p.drawLine(-298,421,298,421);
    line(p,QColor(120,60,22),3);
    p.drawLine(QPointF(-x,y),QPointF(x,y));
    line(p,QColor(255,226,154),2);
    for(int i=0;i<84;i++){
        double u=-x+i*(x*2)/84;
        p.drawLine(QPointF(u,y+2),QPointF(u+2,y+5));
    }
}

inline void tape(QPainter &p,double t) {
    if(t<14.02)return;
    const double f=ease(14.02,15.4,t);
    const double x=-285+570*f;
    plate(p,{-285,339,570*f,38},QColor(246,181,75,217));
    plate(p,{-285,340,570*f,5},QColor(255,230,156,184));
    for(int i=-260;i<x-21;i+=60){
        face(p,{{i*1.,348},{i+10.,348},{i+20.,357},{i+10.,366},{i*1.,366},{i+10.,357}},
             QColor(147,76,25,121));
    }
    if(t>=15.9)return;
    p.save();
    p.translate(x+350*ease(15.41,15.9,t),302-250*ease(15.41,15.9,t)-126*(1-ease(14.02,14.19,t)));
    p.setOpacity(ease(14.02,14.13,t)*(1-ease(15.48,15.9,t)));
    p.rotate(f*598);
    p.setPen(QPen(kraft,5));
    p.setBrush(QColor(255,186,49));
    p.drawEllipse(QPointF(0,0),53,53);
    line(p,QColor(255,234,143),4);
    p.drawArc(QRectF(-45,-45,90,90),53*16,133*16);
    p.setBrush(QColor(71,38,21));
    p.setPen(QPen(paper,8));
    p.drawEllipse(QPointF(0,0),26,26);
    p.restore();
}

inline void stamp(QPainter &p,double t,const QImage &mark) {
    if(t<15.63)return;
    p.save();
    p.translate(2,593);
    p.rotate(-3);
    if(t>=16.42)p.drawImage(QRectF(-164,-55,328,111),mark);
    if(t<17.22){
        const double drop=ease(15.63,16.42,t),lift=ease(16.55,17.22,t);
        p.translate(115*(1-drop)+375*lift, -805*(1-drop)-815*lift);
        p.rotate(-13*(1-drop)+19*lift);
        plate(p,{-182,-33,364,89},ink,12);
        plate(p,{-185,-56,370,85},QColor(100,40,25),13);
        plate(p,{-179,-53,358,71},blend(-53,18,QColor(255,197,125),QColor(165,77,44)),9);
        plate(p,{-53,-172,106,134},ink,29);
        plate(p,{-47,-165,94,120},blend(-165,-45,QColor(196,44,34),QColor(122,26,32)),24);
        plate(p,{-94,-239,188,115},ink,53);
        plate(p,{-88,-234,176,103},blend(-235,-131,QColor(255,105,73),QColor(177,32,31)),50);
        plate(p,{-58,-218,81,15},QColor(255,199,162),8);
        plate(p,{-150,-19,300,7},QColor(116,55,28,144),3);
    }
    for(int side:{-1,1})pop(p,{side*171.,12},t,16.42,side);
    p.restore();
}
}
#endif
