#ifndef LINXTERM_REBOOT_ART_H
#define LINXTERM_REBOOT_ART_H

#include "support_art.h"

namespace reboot_art {
using namespace support_art;
using bug_art::ease;
using bug_art::seed;
using bug_art::label;

inline const QColor ink(9,15,34),white(255,250,227),gold(255,185,51),mint(101,255,180);

inline void oval(QPainter &p,QPointF pos,double rx,double ry,QBrush fill) {
    p.setPen(Qt::NoPen);
    p.setBrush(fill);
    p.drawEllipse(pos,rx,ry);
}

inline double arc(double start,double end,double t) {
    double a=std::clamp((t-start)/(end-start),0.,1.);
    return 4*a*(1-a);
}

inline void glint(QPainter &p,QPointF pos,double size,QColor color) {
    p.save();
    p.translate(pos);
    p.scale(size,size);
    face(p,{{0,-1},{.18,-.17},{.83,0},{.18,.17},{0,1},{-.18,.17},{-.83,0},{-.18,-.17}},color);
    p.restore();
}

inline void wire(QPainter &p,const QPainterPath &path,double width,QColor jacket) {
    for(int layer=0;layer<3;layer++){
        line(p,layer==0?ink:layer==1?jacket:QColor(255,255,255,52),
             layer==0?width+6:layer==1?width:width*.19);
        p.drawPath(layer==2 ? path.translated(0,-.31*width) : path);
    }
}

// Feet are at (0,0). Hands use the same coordinates whether reaching for
// the rope, carrying the plug or flying away from it.
inline void glove(QPainter &p,QPointF from,QPointF at,double angle) {
    QPainterPath arm(from);
    arm.quadTo((from+at)*.5+QPointF(0,18),at);
    wire(p,arm,10,QColor(88,189,49));
    p.save();
    p.translate(at);
    p.rotate(angle);
    plate(p,{-21,-21,42,42},ink,14);
    plate(p,{-17,-17,34,34},white,11);
    plate(p,{-22,-18,16,22},ink,8);
    plate(p,{-18,-14,13,14},white,6);
    line(p,QColor(186,150,116),2);
    for(double x:{0.,7.})p.drawLine(QPointF(x,8),QPointF(x,16));
    p.restore();
}

inline void thumbsUp(QPainter &p,double t,double u) {
    p.save();
    p.translate(64,-32);
    p.rotate(78*(1-u)-9*std::sin(6.2*(t-21.46))*std::exp(-2*std::max(0.,t-21.46)));
    p.scale(.49+.51*u,.49+.51*u);
    QPainterPath arm;
    arm.moveTo(-20,-16);
    arm.quadTo(15,36,51,-4);
    wire(p,arm,16,QColor(97,189,38));
    p.translate(49,-6);
    // Raised thumb, palm, folded fingers and ribbed cuff.
    QPainterPath hand;
    hand.moveTo(-20,3);
    hand.lineTo(-21,-23);
    hand.cubicTo(-20,-34,-6,-38,-8,-63);
    hand.cubicTo(-9,-82,5,-81,12,-66);
    hand.quadTo(18,-55,10,-35);
    hand.lineTo(28,-35);
    hand.lineTo(26,-1);
    hand.quadTo(19,9,4,10);
    hand.closeSubpath();
    p.setPen(QPen(ink,5,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
    p.setBrush(white);
    p.drawPath(hand);
    for(int i=0;i<4;i++){
        double x=5+i*1.3,y=-37+10.5*i;
        plate(p,{x,y,35-3.*i,16},ink,8);
        plate(p,{x+3,y+2.9,29-3.*i,10},white,6);
    }
    plate(p,{-26,0,46,21},ink,6);
    plate(p,{-22,4,38,13},gold,3);
    for(double x:{-14.,-5.,4.})plate(p,{x,5,2,11},QColor(189,103,26));
    if(u>.9)glint(p,{31,-66},9+4*std::sin(8*t),white);
    p.restore();
}

// The tips remain lit after the jolt. The stalks straighten while the
// rest of the headset is still wobbling from the impact.
inline void antennae(QPainter &p,double t,double erect) {
    for(int sign:{-1,1}){
        p.save();
        p.scale(sign,1);
        double x=27+(1-erect)*(26+6*std::sin(9*t+sign));
        double y=-147-48*erect+5*(1-erect)*std::cos(7*t+sign);
        QPainterPath stalk(QPointF(27,-101));
        stalk.quadTo(27,-142,x,y);
        line(p,ink,9);
        p.drawPath(stalk);
        line(p,QColor(166,233,68),3);
        p.drawPath(stalk);
        if(erect>0){
            halo(p,{x,y},23,QColor(255,162,53,int(116*erect)));
            for(int i=0;i<3;i++){
                double f=std::fmod(t*.86+i/3.+sign*.08,1.);
                oval(p,{x+7*std::sin(6*f+sign+t),y-9-35*f},4+6*f,4+7*f,
                     QColor(174,196,209,int(erect*103*(1-f))));
            }
        }
        oval(p,{x,y},10,10,ink);
        oval(p,{x,y},6.5,6.5,erect>.6?gold:QColor(180,250,57));
        oval(p,{x-2,y-2},2.5,2.5,white);
        p.restore();
    }
}

inline void headset(QPainter &p,double t,double erect) {
    p.save();
    p.translate(0,-68);
    p.rotate(erect*(10+16*std::sin(21*t)*std::exp(-2*std::max(0.,t-14.7))));
    line(p,ink,15);
    p.drawArc(QRectF(-66,-68,132,127),0,180*16);
    line(p,QColor(77,103,150),7);
    p.drawArc(QRectF(-66,-68,132,127),0,180*16);
    line(p,QColor(169,203,236),2);
    p.drawArc(QRectF(-68,-71,136,130),110*16,57*16);
    for(int sign:{-1,1}){
        p.save();
        p.scale(sign,1);
        plate(p,{50,-27,30,58},ink,11);
        plate(p,{60,-21,21,46},QColor(39,54,88),9);
        plate(p,{68,-17,16,37},ink,7);
        plate(p,{72,-13,8,29},gold,4);
        plate(p,{60,-18,4,32},QColor(121,150,177),2);
        p.restore();
    }
    QPainterPath mic;
    mic.moveTo(-70,8);
    mic.quadTo(-74,43,-21,42);
    line(p,ink,7);
    p.drawPath(mic);
    line(p,QColor(121,149,173),3);
    p.drawPath(mic);
    plate(p,{-36,34,27,16},ink,7);
    plate(p,{-23,38,8,6},mint,3);
    p.restore();
}

inline void eyes(QPainter &p,double t,int look,bool wide) {
    const bool blink=arc(6.04,6.25,t)>.32 || arc(6.8,6.98,t)>.28;
    for(double x:{-21.,21.}){
        double ry=blink?2:wide?26:19;
        oval(p,{x,-65},19,ry,white);
        if(!blink){
            oval(p,{x+look*8,-64},wide?4:8,wide?6:12,ink);
            oval(p,{x+look*8-2,-69},2.5,2.5,white);
        }
    }
}

inline void technician(QPainter &p,double t,int look,double stride,bool alarm,
                       QPointF left,QPointF right,double approval=0) {
    const double erect=ease(13.82,14.23,t);
    p.save();
    antennae(p,t,erect);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    int blink=(!alarm && std::fmod(t+.29,3.36)<.12)?3:0;
    if(approval>.95 && t>23.37 && t<23.72)blink=2;
    const auto bug=bug_art::beetle(0,int(std::round(stride)),alarm,look,blink);
    p.drawImage(QRectF(-80,-115,160,115),bug,QRectF(0,5,32,23));
    if(t>=5.4 && t<7.85)eyes(p,t,look,false);
    if(t>13.83 && t<15.75)eyes(p,t,0,true);
    if(approval>.45){
        // The same little buck teeth, now inside a broad grin.
        plate(p,{-26,-42,52,11},ink);
        plate(p,{-21,-33,42,10},ink);
        plate(p,{-14,-25,28,6},ink);
        plate(p,{-16,-41,14,10},white);
        plate(p,{2,-41,14,10},white);
        plate(p,{0,-27,12,5},QColor(248,95,105));
    }
    for(int sign:{-1,1}){
        const double lift=std::max(0.,stride*sign)*14;
        plate(p,{sign*33.-19,-19-lift,38,21},ink,7);
        plate(p,{sign*33.-14,-15-lift,28,9},QColor(129,217,45),4);
        // A few soot marks on the cheeks, clear of the eyes.
        if(erect>.7){
            for(int i=0;i<14;i++){
                const double x=sign*(36+19*seed(i+21)),y=-43+17*seed(i);
                plate(p,{x-2,y-3,6,6},QColor(23,25,43,100+i*8));
            }
        }
    }
    headset(p,t,erect);
    glove(p,{-51,-47},left,-15);
    if(approval>0)thumbsUp(p,t,approval);
    else glove(p,{51,-47},right,15);
    p.restore();
}


inline void powerSwitch(QPainter &p,double pressed) {
    oval(p,{0,22},256,69,QColor(5,9,24,91));
    plate(p,{-211,-71,422,92},ink,24);
    oval(p,{0,6},211,63,ink);
    oval(p,{0,-2},206,61,QColor(48,59,82));
    plate(p,{-205,-80,410,77},blend(-60,0,QColor(85,108,135),QColor(29,39,62)),14);
    for(double x=-175;x<=175;x+=35){
        double y=3-23*(x*x)/(175*175);
        face(p,{{x-3,y},{x+11,y},{x,y+19},{x-14,y+19}},gold);
    }
    oval(p,{0,-64},211,76,ink);
    oval(p,{0,-67},205,70,blend(-137,3,QColor(164,187,201),QColor(73,95,124)));
    oval(p,{0,-67},183,58,ink);
    for(double x:{-178.,178.}){
        oval(p,{x,-45},9,5,ink);
        oval(p,{x,-47},6,3,QColor(211,229,252));
    }
    const double top=-145+64*pressed;
    QLinearGradient barrel(-164,0,164,0);
    barrel.setColorAt(0,QColor(132,5,37));
    barrel.setColorAt(.21,QColor(224,19,51));
    barrel.setColorAt(.88,QColor(175,8,38));
    barrel.setColorAt(1,QColor(114,5,36));
    oval(p,{0,-65},164,48,barrel);
    plate(p,{-164,top,328,-65-top},barrel);
    oval(p,{0,top},166,60,QColor(148,8,36));
    oval(p,{0,top-4},161,57,blend(top-62,top+53,QColor(255,107,78),QColor(233,14,41)));
    line(p,QColor(255,192,145),6);
    p.drawArc(QRectF(-149,top-54,298,99),108*16,62*16);
    p.save();
    p.translate(0,top-4);
    p.scale(1,.6);
    line(p,white,15);
    p.drawArc(QRectF(-53,-52,106,106),130*16,280*16);
    p.drawLine(0,-65,0,-7);
    p.restore();
}

inline void boltMark(QPainter &p,double size,QColor color) {
    p.save();
    p.scale(size,size);
    face(p,{{3,-21},{-13,3},{-3,3},{-6,21},{14,-5},{4,-5}},color);
    p.restore();
}

inline void backstage(QPainter &p,double w,double h) {
    const double top=(810-h)/2;
    plate(p,{-w/2,top,w,h},blend(top,620,QColor(44,56,88),QColor(111,127,149)));
    for(int i=-3;i<=3;i++){
        double x=i*222.;
        plate(p,{x-103,top+32,206,514-top},QColor(21,35,54),16);
        plate(p,{x-100,top+36,200,504-top},blend(top,550,QColor(98,125,160),QColor(51,73,101)),14);
        for(int j=0;j<8;j++)plate(p,{x-74,207.+j*16,148,9},ink,4);
        for(int side:{-1,1}){
            oval(p,{x+side*83,518},7,7,QColor(15,28,52));
            line(p,QColor(141,163,182),2);
            p.drawLine(QPointF(x+side*83-3,520),QPointF(x+side*83+3,516));
        }
    }
    for(int i=0;i<4;i++){
        double x=-557+i*82;
        QPainterPath lead;
        lead.moveTo(x,top-10);
        lead.cubicTo(x+7,405-i*72,x+146,128,x+220,top-15);
        wire(p,lead,12,i%2?QColor(199,92,72):QColor(48,161,173));
    }
    plate(p,{-w/2,571,w,h/2},blend(571,809,QColor(40,52,82),QColor(91,118,129)));
    for(double x=-w;x<w;x+=127){
        line(p,QColor(125,146,166,95),2);
        p.drawLine(QPointF(x,572),QPointF(x*1.8,405+h/2));
    }
    for(double y:{578.,622.,704.,795.})plate(p,{-w/2,y,w,2},QColor(22,38,69,109));
    for(int i=0;i<3;i++){
        QPainterPath loop;
        loop.moveTo(w/2+20,675+28*i);
        loop.cubicTo(174,686-i*111,180,792,490,405);
        wire(p,loop,14,i%2?QColor(43,177,176):QColor(99,79,151));
    }
    // An oversized fictional connector on a tiny terminal-shaped power supply.
    oval(p,{397,564},174,27,QColor(8,15,35,151));
    plate(p,{284,348,225,216},ink,29);
    plate(p,{290,354,213,200},blend(350,550,QColor(169,196,217),QColor(57,74,103)),24);
    plate(p,{299,365,200,177},QColor(42,58,86),19);
    plate(p,{277,412,54,110},ink,10);
    plate(p,{270,422,38,90},QColor(92,115,150),6);
    plate(p,{263,428,30,77},ink,6);
    plate(p,{348,390,123,99},ink,14);
    line(p,QColor(80,160,167),8);
    p.drawPolyline(QPolygonF{{376,417},{396,437},{376,457}});
    p.drawLine(412,456,439,456);
    for(int i=0;i<6;i++)plate(p,{348.+i*20,508,11,11},ink,3);
    for(int i=0;i<73;i++){
        double x=(seed(i)-.5)*w;
        oval(p,{x,115+534*seed(i+97)},1.7,1.7,QColor(210,230,228,131));
    }
}

inline void plug(QPainter &p,double w,QPointF pos,double t) {
    QPainterPath cord;
    const double x=pos.x(),y=pos.y();
    cord.moveTo(-w/2-6,646);
    cord.cubicTo(-w*.37,588,-w*.27,695,-w*.18,677);
    cord.cubicTo(-w*.07,672,x-235,607+15*std::sin(4*t),x-57,y);
    wire(p,cord,22,QColor(57,73,100));
    p.save();
    p.translate(pos);
    p.rotate(9*(1-ease(10.1,10.95,t)));
    const double exposed=std::clamp(263.-x-39,0.,59.);
    for(double pin:{-16.,16.}){
        plate(p,{39,pin-8,exposed,16},ink,6);
        plate(p,{39,pin-5,std::max(0.,exposed-4),10},QColor(252,210,114),4);
    }
    plate(p,{-87,-22,55,44},ink,7);
    for(double i=-82;i<=-52;i+=10)plate(p,{i,-19,6,38},QColor(86,104,130),3);
    plate(p,{-58,-42,115,84},ink,20);
    plate(p,{-53,-37,106,74},blend(-37,37,QColor(255,218,97),QColor(247,129,26)),16);
    plate(p,{33,-45,20,90},ink,5);
    plate(p,{37,-41,11,82},gold,3);
    for(int i=0;i<3;i++)plate(p,{-43.+i*8,-25,4,50},QColor(180,96,20),2);
    boltMark(p,1.25,ink);
    p.restore();
}

// A single local corona with branching, travelling sparks. No screen flash.
inline void discharge(QPainter &p,QPointF body,double t) {
    double u=t-13.82;
    if(u<0 || u>=1.65)return;
    double strength=ease(0,.09,u)*(1-ease(.74,1.65,u));
    p.save();
    p.setOpacity(strength);
    halo(p,body,267,QColor(48,193,255,59));
    halo(p,{261,465},137,QColor(111,234,255,129));
    for(int i=0;i<10;i++){
        const double angle=.62831853*i+.07*std::sin(18*u+i);
        QPointF dir(std::cos(angle),std::sin(angle)),perp(-dir.y(),dir.x());
        QPointF begin=i?body+dir*109:QPointF(265,466);
        QPointF end=i?body+dir*(164+seed(i)*77):body+QPointF(84,-9);
        QPolygonF crack;
        for(int j=0;j<=7;j++){
            double offset=(j==0||j==7)?0:std::sin(19*u+i+j*2.78)*17;
            crack<<begin+(end-begin)*(j/7.)+perp*offset;
        }
        line(p,QColor(54,175,255,154),14);
        p.drawPolyline(crack);
        line(p,i%3?QColor(193,255,255):QColor(255,228,86),5);
        p.drawPolyline(crack);
        glint(p,end,8+6*std::sin(13*u+i),white);
    }
    for(int i=0;i<48;i++){
        double dt=std::max(0.,u-seed(i+125)*.75);
        double vx=(seed(i+98)-.5)*547,vy=-60-seed(i+512)*275;
        QPointF start=body+QPointF(vx*dt,vy*dt+273*dt*dt+55);
        line(p,i%2?gold:white,3);
        p.drawLine(start,start+QPointF(vx,vy+546*dt)*.04);
    }
    p.restore();
}
}
#endif
