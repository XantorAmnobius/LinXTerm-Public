#ifndef LINXTERM_HOLIDAY_ART_H
#define LINXTERM_HOLIDAY_ART_H

#include "fubar_art.h"

namespace holiday_art {
using namespace support_art;
using bug_art::ease;
using bug_art::seed;
using pebkac_art::arc;
using pebkac_art::curve;
using layer8_art::ink;
using layer8_art::gold;
using layer8_art::white;
using layer8_art::mint;
using layer8_art::blue;
using layer8_art::steel;
using layer8_art::disc;
using layer8_art::light;
using layer8_art::glove;
using fubar_art::star;

inline const QColor holly(8,93,82),ruby(204,35,67),ice(180,231,248),plum(72,27,76);

inline void outline(QPainter &p,QPointF at,double r,QColor color,double stroke=4){
    disc(p,at,r,ink);
    disc(p,at,r-stroke,color);
}

inline void moon(QPainter &p){
    halo(p,{-436,148},156,QColor(255,241,187,93));
    disc(p,{-436,148},66,QColor(255,245,212));
    for(int i=0;i<8;i++){
        double a=seed(i)*6.283;
        disc(p,{-436+std::cos(a)*43,148+std::sin(a)*43},4+9*seed(i+17),QColor(235,211,178,117));
    }
}

inline void pine(QPainter &p,double x,double y,double height){
    p.save();
    p.translate(x,y);
    p.scale(height/180,height/180);
    plate(p,{-7,-35,14,36},ink);
    for(int k=0;k<3;k++){
        double r=52-k*9.,v=-19.-k*41;
        face(p,{{0,v-81},{r,v},{0,v-12},{-r,v}},QColor(12,61,82));
        face(p,{{0,v-84},{r*.76,v-22},{r*.23,v-42},{0,v-29},{-r*.22,v-42},{-r*.7,v-26}},ice);
    }
    p.restore();
}

// Paint the winter village once. Shadows and window lights turn on with the tree.
inline void village(QPainter &p,QRectF bounds,bool lit){
    double top=bounds.top();
    plate(p,bounds,blend(top,620,QColor(8,16,55),QColor(84,96,154)));
    for(int j=0;j<3;j++){
        for(double x=bounds.left();x<bounds.right();x+=4){
            double y=185+116*std::sin(.008*x+j*.7)+59*std::cos(.013*x)+j*29;
            plate(p,{x,y-231,4.1,247},blend(y-231,y+16,QColor(0,251,231,0),
                  j==2?QColor(109,109,255,36):QColor(40,234,201,42)));
        }
    }
    for(int i=0;i<154;i++)disc(p,{(seed(i)-.5)*bounds.width(),top+(500-top)*seed(i+60)},.72+1.1*seed(i+80),white);
    moon(p);
    for(int i=0;i<17;i++){
        double x=(seed(i+153)-.5)*bounds.width()*1.28;
        double y=189+178*seed(i+22);
        face(p,{{x-311,573},{x,y},{x+311,573}},QColor(53,77,129));
        face(p,{{x-94,y+(573-y)*.303},{x,y},{x+102,y+(573-y)*.328},
                {x+26,y+51},{x-11,y+91},{x-27,y+49}},QColor(132,186,216));
    }
    plate(p,{bounds.left(),521,bounds.width(),bounds.bottom()-521},blend(521,833,ice,QColor(94,143,198)));
    for(int i=0;i<26;i++)pine(p,(seed(i+311)-.5)*bounds.width(),538+seed(i)*58,93+136*seed(i+130));
    for(int i=-10;i<=10;i++){
        double x=i*163+34;
        if(std::abs(x)>bounds.right()+127)continue;
        double base=569+32*seed(i+16);
        p.save();
        p.translate(x,base);
        plate(p,{-72,-117,144,117},ink,6);
        plate(p,{-67,-110,134,110},i%2?QColor(147,63,75):QColor(44,105,125),5);
        plate(p,{30,-166,25,61},ink,3);
        face(p,{{-83,-109},{0,-171},{83,-109}},ruby,ink,7);
        line(p,white,16);
        p.drawLine(-82,-116,0,-175);
        p.drawLine(0,-175,83,-116);
        for(int j:{-1,1}){
            double a=j*37.;
            if(lit)halo(p,{a,-60},62,QColor(255,164,47,184));
            plate(p,{a-22,-89,44,52},ink,5);
            plate(p,{a-17,-84,34,42},lit?gold:QColor(23,49,78),3);
            plate(p,{a-2,-85,4,43},ink);
            plate(p,{a-19,-65,38,4},ink);
        }
        p.restore();
    }
    for(int i=0;i<12;i++){
        p.setPen(Qt::NoPen);
        p.setBrush(i%2?ice:QColor(218,245,255));
        p.drawEllipse(QPointF((seed(i+18)-.5)*bounds.width(),620+93*seed(i)),381.,61.);
    }
    plate(p,{bounds.left(),682,bounds.width(),bounds.bottom()-682},blend(682,888,QColor(214,243,250),QColor(112,165,210)));
    for(int i=0;i<155;i++)disc(p,{(seed(i)-.5)*bounds.width(),690+(bounds.bottom()-690)*seed(i+29)},1+seed(i+43)*3,white);
}

inline void wool(QPainter &p,QPointF at,double r){
    disc(p,at,r+3,ink);
    disc(p,at,r,ice);
    disc(p,at+QPointF(-2,-3),r*.85,white);
}

inline void santaHat(QPainter &p,double t){
    QPainterPath hat;
    hat.moveTo(-66,-112);
    hat.cubicTo(-132,-133,-116,-241,8,-197);
    hat.quadTo(56,-178,63,-111);
    hat.lineTo(-65,-112);
    line(p,ink,6);
    p.setBrush(blend(-187,-116,QColor(243,39,69),QColor(156,28,59)));
    p.drawPath(hat);
    plate(p,{-74,-128,145,30},ink,13);
    plate(p,{-69,-124,135,20},white,9);
    for(int i=0;i<10;i++)disc(p,{-55.+12*i,-110},7,white);
    wool(p,{-90+3*std::sin(t*5),-137+6*std::cos(t*7)},20);
}

inline void scarf(QPainter &p){
    p.save();
    p.rotate(-8);
    plate(p,{24,-42,26,63},ink,4);
    plate(p,{28,-39,18,56},ruby,3);
    for(int i=0;i<3;i++)plate(p,{28,-15.+12*i,18,5},white);
    p.restore();
    plate(p,{-65,-42,131,24},ink,9);
    plate(p,{-60,-38,121,16},ruby,5);
    for(int i=0;i<5;i++)plate(p,{-49.+22*i,-38,8,16},white,2);
}

inline void goldenStar(QPainter &p,QPointF center,double r,double spin,bool lit){
    p.save();
    p.translate(center);
    p.rotate(spin);
    if(lit)halo(p,{0,0},r*2.4,QColor(255,196,54,223));
    QPolygonF pts;
    for(int i=0;i<10;i++){
        double a=i*.62831853;
        pts<<QPointF(std::sin(a),-std::cos(a))*(i%2?r*.5:r);
    }
    face(p,pts,lit?white:gold,ink,6);
    for(int i=0;i<10;i+=2)face(p,{{0,0},pts[i],pts[i+1]},lit?gold:QColor(244,134,34));
    p.restore();
}

inline void parcel(QPainter &p,double lid){
    plate(p,{-153,-71,306,195},ink,15);
    plate(p,{-145,-68,290,184},holly,12);
    for(int i=0;i<9;i++)plate(p,{-132.+30*i,-63,9,174},QColor(32,155,109),4);
    plate(p,{-27,-68,54,184},gold,2);
    p.save();
    p.translate(-72*lid,-161*lid);
    p.rotate(-24*lid);
    for(int s:{-1,1}){
        curve(p,{0,-91},{s*94.,-211},{s*79.,-118},ink,21);
        curve(p,{0,-91},{s*94.,-211},{s*79.,-118},ruby,12);
        curve(p,{s*79.,-118},{s*78.,-95},{0,-96},ruby,12);
    }
    plate(p,{-166,-106,332,65},ink,9);
    plate(p,{-159,-99,318,51},ruby,7);
    plate(p,{-29,-99,58,51},gold);
    p.restore();
}

inline void sleigh(QPainter &p){
    curve(p,{-184,-60},{-192,32},{-103,32},ink,22);
    curve(p,{-184,-60},{-192,32},{-103,32},gold,10);
    for(int s:{-1,1}){
        plate(p,{s*90.-11,-20,22,48},ink,4);
        plate(p,{s*90.-6,-20,12,48},gold,3);
    }
    plate(p,{-121,21,280,21},ink,10);
    plate(p,{-117,27,271,9},gold,4);
    QPainterPath wood;
    wood.moveTo(-181,-128);
    wood.cubicTo(-123,-140,-117,-74,-24,-81);
    wood.quadTo(130,-75,158,-148);
    wood.quadTo(188,3,83,-1);
    wood.lineTo(-118,-1);
    wood.quadTo(-169,-9,-181,-128);
    line(p,ink,9);
    p.setBrush(blend(-126,0,ruby,QColor(145,22,54)));
    p.drawPath(wood);
    line(p,gold,7);
    p.drawLine(-112,-20,107,-20);
    for(int s:{-1,1})disc(p,{s*88.,-42},7,gold);
    goldenStar(p,{0,-47},32,0,false);
}

inline void reindeer(QPainter &p,const QImage &ant,double t){
    p.save();
    p.scale(-1.23,1.23);
    p.rotate(4*std::sin(t*19));
    p.drawImage(QPointF(-52,-54),ant);
    disc(p,{41,-11},6,ruby);
    for(int i:{-1,1}){
        line(p,ink,6);
        p.drawLine(22+i*7,-24,22+i*17,-58);
        p.drawLine(22+i*14,-43,22+i*28,-48);
        line(p,gold,3);
        p.drawLine(22+i*7,-24,22+i*17,-58);
        p.drawLine(22+i*14,-43,22+i*28,-48);
    }
    p.restore();
}

inline void partyHat(QPainter &p,double t){
    p.save();
    p.rotate(7*std::sin(t*3));
    face(p,{{-54,-105},{36,-105},{-8,-205}},ruby,ink,6);
    for(int i=0;i<4;i++)plate(p,{-16.-8*i,-184.+20*i,16.+16*i,9},gold,3);
    wool(p,{-8,-203},12);
    p.restore();
}

inline void moustache(QPainter &p,QPointF at){
    for(int s:{-1,1}){
        p.save();
        p.translate(at);
        p.scale(s,1);
        QPainterPath side;
        side.moveTo(-2,3);
        side.cubicTo(11,-32,53,23,59,-15);
        side.cubicTo(68,22,26,25,-2,3);
        p.fillPath(side,ink);
        p.restore();
    }
}

inline void bowler(QPainter &p){
    plate(p,{-68,-170,136,107},ink,43);
    plate(p,{-66,-109,132,27},QColor(141,93,66),4);
    plate(p,{-91,-89,182,23},ink,11);
    plate(p,{-52,-155,58,10},QColor(81,67,78),4);
}

inline void banner(QPainter &p,QString words,double y,double phase,QColor color){
    if(phase<=0)return;
    p.save();
    p.translate(0,y);
    p.scale(phase,phase);
    for(int s:{-1,1}){
        p.save();
        p.scale(s,1);
        face(p,{{294,-32},{462,-32},{430,13},{462,58},{313,58}},color,ink,6);
        face(p,{{320,58},{365,34},{320,29}},ink);
        p.restore();
    }
    plate(p,{-372,-56,744,106},ink,20);
    plate(p,{-365,-49,730,92},gold,14);
    plate(p,{-360,-44,720,82},color,10);
    lettering(p,{-338,-51,676,92},words,66,white);
    for(int s:{-1,1})star(p,{s*408.,6},.65);
    p.restore();
}
}
#endif
