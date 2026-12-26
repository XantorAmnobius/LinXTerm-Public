#ifndef LINXTERM_DNS_ART_H
#define LINXTERM_DNS_ART_H

#include "support_art.h"

namespace dns_art {
using namespace support_art;
using bug_art::ease;
using bug_art::label;
using bug_art::seed;

inline const QColor ink(8,12,30),cream(255,249,224),mint(98,255,181),yellow(255,216,24);
inline const QColor colors[]={{25,202,221},{251,69,88},{143,100,249},{27,190,132},
                              {255,129,52},{49,134,255},{229,76,176},{24,208,193}};

inline double pulse(double a,double b,double t) {
    double u=std::clamp((t-a)/(b-a),0.,1.);
    return 4*u*(1-u);
}

inline void oval(QPainter &p,QPointF at,double rx,double ry,QColor color) {
    p.setBrush(color);
    p.setPen(Qt::NoPen);
    p.drawEllipse(at,rx,ry);
}

inline void cable(QPainter &p,const QPainterPath &path,QColor jacket,double size) {
    line(p,QColor(2,5,20,112),size+7);
    p.drawPath(path.translated(2,5));
    line(p,ink,size+5);
    p.drawPath(path);
    line(p,jacket.darker(164),size);
    p.drawPath(path);
    line(p,jacket,size*.72);
    p.drawPath(path.translated(0,-size*.12));
    line(p,QColor(255,255,255,112),size*.16);
    p.drawPath(path.translated(0,-size*.29));
}

// A translucent, latch-topped plug. The lead enters from below.
inline void plug(QPainter &p,QPointF at,double angle,QColor jacket,double size) {
    p.save();
    p.translate(at);
    p.rotate(angle);
    p.scale(size,size);
    plate(p,{-18,-51,36,46},ink,4);
    plate(p,{-15,-48,30,39},QColor(185,221,230),3);
    for(int i=0;i<8;i++){
        const double x=-13+3.4*i;
        plate(p,{x,-47,2.4,13},QColor(164,98,31));
        plate(p,{x,-46,1.4,9},QColor(255,215,135));
        plate(p,{x,-28,2.4,17},colors[i].darker(120));
    }
    face(p,{{-6,-33},{6,-33},{10,-14},{-10,-14}},QColor(238,253,255,187),ink,2.5);
    plate(p,{-21,-13,42,31},ink,6);
    plate(p,{-17,-10,34,24},jacket,4);
    plate(p,{-13,14,26,20},ink,3);
    for(int i=0;i<3;i++)plate(p,{-10,14.+6*i,20,4},jacket,2);
    plate(p,{-14,-7,5,17},QColor(255,255,255,107),2);
    p.restore();
}

inline void jack(QPainter &p,QPointF at,double size) {
    p.save();
    p.translate(at);
    p.scale(size,size);
    plate(p,{-28,-24,56,48},QColor(121,151,177),6);
    plate(p,{-25,-21,50,41},ink,4);
    plate(p,{-10,-21,20,7},QColor(71,90,115),1);
    for(int j=0;j<8;j++)plate(p,{-19.+5*j,11,3,7},QColor(196,148,88));
    p.restore();
}

inline void grille(QPainter &p,double x,double y,int count) {
    for(int i=0;i<count;i++){
        double left=x+i*11;
        plate(p,{left,y,6,25},QColor(87,108,128),3);
        plate(p,{left,y,6,22},ink,3);
    }
}

// Brushed metal side banks, backplane and patch bays. Only LEDs change.
inline void rack(QPainter &p,double w,double h) {
    double top=405-h/2;
    plate(p,{-w/2,top,w,h},blend(top,810,QColor(32,47,79),QColor(8,16,38)));
    for(double y=top;y<405+h/2;y+=96){
        plate(p,{-w/2,y,w,3},ink);
        plate(p,{-w/2,y+4,w,1},QColor(92,128,144,94));
    }
    plate(p,{-411,25,822,753},ink,26);
    plate(p,{-402,35,804,736},blend(35,771,QColor(8,21,45),QColor(21,45,61)),22);
    for(double x=-377;x<385;x+=19)
        for(double y=53;y<756;y+=19)oval(p,{x,y},2,2,QColor(69,106,129,79));
    halo(p,{0,425},436,QColor(34,151,170,83));
    for(int side:{-1,1}){
        p.save();
        p.scale(side,1);
        for(double x=418;x<w*.5;x+=203){
            plate(p,{x-8,top,14,h},ink);
            plate(p,{x-5,top,3,h},QColor(95,133,156));
            for(int j=-1;j<6;j++){
                double y=81+j*138;
                plate(p,{x,y-6,182,135},ink,8);
                plate(p,{x+4,y-2,174,123},blend(y,y+122,QColor(65,85,116),QColor(31,44,71)),6);
                plate(p,{x+9,y+3,163,3},QColor(127,164,183,146));
                for(int sign:{-1,1}){
                    double cx=x+90+sign*72;
                    oval(p,{cx,y+18},6,6,ink);
                    line(p,QColor(126,151,165),2);
                    p.drawLine(QPointF(cx-2,y+20),QPointF(cx+2,y+16));
                }
                grille(p,x+60,y+12,6);
                for(int i=0;i<2;i++)jack(p,{x+56+i*69,y+71},1.01);
            }
        }
        p.restore();
    }
    for(double y:{54.,736.}){
        plate(p,{-366,y-26,732,61},ink,8);
        plate(p,{-362,y-22,724,51},blend(y-22,y+28,QColor(64,88,122),QColor(28,39,64)),6);
        for(int i=0;i<12;i++)jack(p,{-319.+58*i,y+2},.81);
    }
}

inline void lights(QPainter &p,double w,double t) {
    bool online=t>=17.75;
    for(int side:{-1,1}){
        for(double x=418;x<w*.5;x+=203)for(int j=0;j<5;j++){
            for(int k=0;k<6;k++){
                int n=j*7+k+side;
                const bool lost=t>8.27 && !online && (t-8.27)*5.2>n;
                auto c=lost?QColor(255,78,66):online?mint:QColor(54,209,245);
                QPointF a(side*(x+38+21*k),187+j*138);
                bool lit=std::sin(t*(lost?5:12)+n*51)>(online?-.88:-.19);
                plate(p,{a.x()-6,a.y()-3,12,6},lit?c:ink,2);
                if(lit)halo(p,a,12,QColor(c.red(),c.green(),c.blue(),94));
            }
        }
    }
    for(double y:{56.,738.})for(int i=0;i<12;i++){
        if(std::sin(t*8+i*1.6)<.18)continue;
        plate(p,{-310.+58*i,y-15,8,4},online?mint:t>9?QColor(255,80,78):QColor(121,219,255),1);
    }
}

// The tester flips from a scanning row of lights to an error cross.
inline void tester(QPainter &p,QPointF pos,double rot,double t) {
    p.save();
    p.translate(pos);
    p.rotate(rot);
    plate(p,{-38,-70,76,141},ink,13);
    plate(p,{-33,-64,66,129},QColor(217,83,50),10);
    plate(p,{-27,-54,54,109},QColor(42,51,67),7);
    plate(p,{-22,-47,44,56},ink,5);
    if(t<8.35){
        for(int j=0;j<5;j++)plate(p,{-14,-39.+9*j,28,5},int(t*12)%5==j?mint:QColor(24,79,82),1);
    }else{
        line(p,QColor(255,94,80),6);
        p.drawLine(-12,-31,12,-7);
        p.drawLine(12,-31,-12,-7);
    }
    oval(p,{0,31},13,13,ink);
    oval(p,{0,30},8,8,t<8.35?mint:QColor(254,89,75));
    jack(p,{0,-67},.43);
    p.restore();
}

inline void arm(QPainter &p,int side,QPointF hand,double shrug) {
    const QPointF shoulder(80*side,48-23*shrug);
    QPainterPath sleeve(shoulder);
    sleeve.quadTo(QPointF(side*142,120-57*shrug),hand);
    cable(p,sleeve,QColor(123,207,40),25);
}

inline void mitten(QPainter &p,QPointF pos,int side,double open,double angle=0) {
    p.save();
    p.translate(pos);
    p.scale(side,1);
    p.rotate(angle);
    plate(p,{-23,-1,47,31},ink,9);
    plate(p,{-18,5,37,18},QColor(37,168,176),6);
    plate(p,{-29,-34,63,53},ink,17);
    plate(p,{-24,-29,53,42},cream,14);
    // Fan the fingers out into an upturned palm as he shrugs.
    for(int i=2;i>=0;i--){
        QPointF base(14,-22+12*i);
        QPointF tip(26+open*(38-i*6),base.y()-open*(23-6*i));
        line(p,ink,20);
        p.drawLine(base,tip);
        line(p,cream,13);
        p.drawLine(base,tip);
    }
    p.save();
    p.translate(-19,-19);
    p.rotate(-42+18*open);
    plate(p,{-11,-29,26,40},ink,11);
    plate(p,{-6,-24,16,34},cream,9);
    p.restore();
    oval(p,{0,-9},20,18,cream);
    p.restore();
}

inline void tech(QPainter &p,double t,int look,double feet,double shrug,bool alarm) {
    // Keep the face and moving antennae of the original green bug.
    p.save();
    for(int side:{-1,1}){
        double y=108-15*side*feet;
        line(p,ink,24);
        p.drawLine(QPointF(side*44,72),QPointF(side*54,y+17));
        plate(p,{side*58.-33,y,66,36},ink,11);
        plate(p,{side*58.-26,y+4,52,21},QColor(60,125,151),8);
        plate(p,{side*58.-27,y+24,54,5},QColor(159,210,206),2);
    }
    int blink=std::fmod(t+.73,3.1)<.117?3:0;
    if(t>22.87&&t<23.19)blink=1;
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    p.drawImage(QRectF(-120,-112.5,240,210),bug_art::beetle(0,int(t*9)%3-1,alarm,look,blink));
    for(int side:{-1,1}){
        p.save();
        p.scale(side,1);
        if(shrug>.12 || alarm){
            line(p,ink,8);
            const double y=-44-shrug*(side<0?14:4);
            p.drawLine(QPointF(13,y),QPointF(49,y-7+shrug*11));
        }
        if(t>10.4 && t<17.77){
            double f=std::fmod(t*1.64+side*.18,1.);
            p.setOpacity(1-f);
            p.translate(108+27*f,-48+98*f*f);
            face(p,{{0,-16},{-8,0},{-5,8},{4,8},{8,1}},QColor(113,226,252),ink,2);
        }
        p.restore();
    }
    // Work belt, buckle, pouches and insulated screwdriver.
    plate(p,{-96,68,192,37},ink,7);
    plate(p,{-92,73,184,26},QColor(132,65,42),6);
    plate(p,{-25,69,50,36},QColor(240,182,113),6);
    plate(p,{-17,76,34,22},ink,4);
    label(p,{-16,74,32,23},17,mint,">_");
    for(int side:{-1,1}){
        plate(p,{side*77.-26,70,52,49},ink,7);
        plate(p,{side*77.-21,77,42,37},QColor(170,79,47),5);
        plate(p,{side*77.-21,74,42,15},QColor(218,124,70),4);
        oval(p,{side*77.,89},4,4,ink);
    }
    p.translate(92,101);
    p.rotate(13);
    plate(p,{-4,-41,9,55},QColor(190,213,228),3);
    plate(p,{-9,-51,19,33},ink,6);
    plate(p,{-6,-49,13,28},QColor(35,187,212),5);
    p.restore();
}

inline void dnsTag(QPainter &p,QPointF pos,double rotation) {
    p.save();
    p.translate(pos);
    p.rotate(rotation);
    face(p,{{-52,-17},{-39,-31},{50,-31},{50,29},{-52,29}},ink,ink,5);
    face(p,{{-49,-14},{-37,-27},{46,-27},{46,24},{-49,24}},yellow);
    oval(p,{-37,-15},4,4,ink);
    lettering(p,{-37,-24,80,44},"DNS",32,ink);
    p.restore();
}

inline void patchCord(QPainter &p,QPointF grip,double t) {
    p.save();
    p.translate(grip);
    p.rotate(5*std::sin(6*t));
    QPainterPath loop;
    loop.moveTo(-29,-59);
    loop.cubicTo(-34,-13,14,2,37,37);
    loop.cubicTo(128,166,-88,172,-21,42);
    loop.cubicTo(-3,7,35,-26,34,-77);
    cable(p,loop,yellow,14);
    plug(p,{-29,-71},-13,yellow,.85);
    plug(p,{36,-83},15,yellow,.85);
    dnsTag(p,{27,83},-9+7*std::sin(5*t));
    p.restore();
}
}
#endif
