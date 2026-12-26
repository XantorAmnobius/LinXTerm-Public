#ifndef LINXTERM_ID10T_ART_H
#define LINXTERM_ID10T_ART_H

#include "layer8_art.h"

namespace id10t_art {
using namespace support_art;
using bug_art::ease;
using pebkac_art::arc;
using pebkac_art::curve;
using layer8_art::ink;
using layer8_art::white;
using layer8_art::mint;
using layer8_art::gold;
using layer8_art::red;
using layer8_art::disc;
using layer8_art::light;
using layer8_art::glove;
using layer8_art::stripes;

inline const QColor lagoon(19,73,86),aqua(95,222,214),alloy(100,154,163),orange(255,130,50);

inline void rim(QPainter &p,QPointF at,double radius,QColor color,double weight){
    line(p,color,weight);
    p.drawEllipse(at,radius,radius);
}

inline void sparkles(QPainter &p,QPointF at,double size,double t){
    for(int i=0;i<5;i++){
        double a=1.25664*i+.37;
        QPointF spot=at+QPointF(std::sin(a),std::cos(a))*(size*(1+.12*std::sin(9*t+a)));
        p.save();
        p.translate(spot);
        p.scale(.7,.7+.41*std::sin(t*8+i));
        face(p,{{0,-23},{5,-6},{18,0},{5,5},{0,22},{-5,6},{-18,0},{-5,-6}},white);
        p.restore();
    }
}

// The lab coat fits over the legs of the original pixel beetle.
// Its right sleeve and hand are posed separately to hold the scanner or guard.
inline void scientist(QPainter &p,double t,int look,bool startled,bool smug,double tilt){
    p.save();
    p.rotate(tilt);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    int blink=smug || std::fmod(t+.71,3.75)<.105?3:0;
    p.drawImage(QRectF(-96,-176,192,168),bug_art::beetle(0,int(t*6)%3-1,startled,look,blink));
    if(startled){
        for(int s:{-1,1}){
            line(p,gold,6);
            p.drawLine(83*s,-142,100*s,-163);
            p.drawLine(91*s,-131,111*s,-136);
        }
    }
    if(smug)curve(p,{-17,-56},{0,-42},{17,-56},ink,5);
    for(int s:{-1,1}){
        plate(p,{s*37.-23,-17,47,19},ink,9);
        plate(p,{s*37.-17,-11,32,6},aqua,3);
    }
    face(p,{{-59,-46},{-22,-39},{18,-39},{55,-51},{68,-13},{-65,-13}},white,ink,5);
    face(p,{{-22,-40},{0,-18},{20,-40}},lagoon,ink,3);
    face(p,{{-6,-39},{7,-39},{3,-26},{-3,-26}},red);
    plate(p,{26,-36,25,15},alloy,3);
    plate(p,{29,-42,5,12},red,1);
    plate(p,{37,-44,4,14},ink,1);
    // Clipboard with inspection marks.
    p.save();
    p.translate(-83,-51);
    p.rotate(-16+3*std::sin(t*3));
    plate(p,{-32,-42,64,88},ink,6);
    plate(p,{-27,-37,54,78},orange,3);
    plate(p,{-22,-32,44,67},white,1);
    plate(p,{-14,-41,28,13},lagoon,3);
    for(int i=0;i<3;i++){
        double y=-16.+16*i;
        plate(p,{-2,y,18,4},alloy,2);
        if(t>3.68+i*.2){
            line(p,lagoon,3);
            p.drawLine(-16,int(y),-13,int(y)+3);
            p.drawLine(-13,int(y)+3,-8,int(y)-5);
        }
    }
    glove(p,{-23,16},-6);
    p.restore();
    p.restore();
}

inline void sleeve(QPainter &p,QPointF base,QPointF end,double width){
    QPointF elbow=(base+end)*.5+QPointF(-3,37);
    curve(p,base,elbow,end,ink,width+13);
    curve(p,base,elbow,end,white,width);
    curve(p,base+QPointF(0,9),elbow+QPointF(0,12),end+QPointF(0,9),QColor(156,197,202),width*.29);
}

inline void sunflower(QPainter &p,QPointF at,double size){
    p.save();
    p.translate(at);
    p.scale(size,size);
    p.rotate(19);
    QPainterPath hull;
    hull.moveTo(0,-44);
    hull.cubicTo(23,-16,36,38,0,38);
    hull.cubicTo(-36,38,-23,-16,0,-44);
    line(p,ink,5);
    p.setBrush(QColor(66,44,56));
    p.drawPath(hull);
    for(int s:{-1,1})curve(p,{s*2.,-31},{s*21.,16},{s*5.,32},white,5);
    p.restore();
}

inline void bench(QPainter &p,QRectF bounds){
    plate(p,bounds,blend(bounds.top(),bounds.bottom(),QColor(18,30,54),QColor(20,111,116)));
    for(double x=0;x<bounds.right()+190;x+=181){
        for(int s:{-1,1}){
            double xx=s*x;
            plate(p,{xx-8,bounds.top(),16,bounds.height()},ink);
            plate(p,{xx-5,bounds.top(),6,bounds.height()},lagoon);
            for(double y=324;y<bounds.bottom()+120;y+=93)disc(p,{xx,y},3,alloy);
        }
    }
    for(double y:{162.,210.,562.,615.}){
        plate(p,{bounds.left(),y,bounds.width(),28},ink);
        plate(p,{bounds.left(),y+6,bounds.width(),16},lagoon);
        plate(p,{bounds.left(),y+6,bounds.width(),3},alloy);
    }
    for(int s:{-1,1}){
        for(double x=596;x<bounds.right()+50;x+=132){
            plate(p,{s*x-24,109,48,520},ink,18);
            plate(p,{s*x-15,120,30,504},lagoon,15);
            for(int k=0;k<16;k++)plate(p,{s*x-10,132.+k*30,20,18},alloy,4);
        }
    }
    plate(p,{bounds.left(),631,bounds.width(),bounds.bottom()-631},blend(631,731,alloy,lagoon));
    for(double x=-1450;x<=1450;x+=94){
        line(p,lagoon,4);
        p.drawLine(QPointF(x,631),QPointF(x*1.5,810));
    }
    plate(p,{bounds.left(),673,bounds.width(),bounds.bottom()-673},ink);
    stripes(p,{bounds.left(),681,bounds.width(),21});
}

inline void wheel(QPainter &p,double angle,double drive,bool turbo){
    p.save();
    p.translate(185,373);
    for(int s:{-1,1}){
        face(p,{{-11,42},{11,42},{s*188.+31,279},{s*188.-29,279}},alloy,ink,10);
        plate(p,{s*185.-62,264,124,25},ink,9);
        plate(p,{s*185.-52,269,104,8},aqua,4);
    }
    QColor powered=turbo?gold:aqua;
    disc(p,{0,0},238,ink);
    disc(p,{0,0},228,lagoon);
    halo(p,{0,0},247,QColor(9,15,40,229));
    p.save();
    p.rotate(-angle);
    for(int i=0;i<8;i++){
        p.rotate(45);
        plate(p,{-13,-213,26,210},ink,7);
        plate(p,{-7,-213,14,210},lagoon,5);
        plate(p,{-3,-199,6,79},QColor(50,110,123),3);
    }
    rim(p,{0,0},210,ink,18);
    rim(p,{0,0},229,powered,5);
    for(int i=0;i<48;i++){
        p.rotate(7.5);
        plate(p,{-9,-225,18,27},ink,4);
        plate(p,{-5,-223,10,23},i%6?alloy:gold,3);
        if(i%6==0)disc(p,{0,-213},4,white);
    }
    layer8_art::cog(p,{0,0},0,alloy,43);
    disc(p,{0,0},15,ink);
    light(p,{0,0},7,drive>0?powered:alloy);
    p.restore();
    if(drive>0){
        for(int i=0;i<4;i++){
            line(p,i%2?white:powered,3+drive);
            p.drawArc(QRectF(-243,-243,486,486),int((angle+i*90)*16),int(16*drive*15));
        }
    }
    p.restore();
}

// Phase follows the drum angle, including any extra turn from mouse motion.
inline void runner(QPainter &p,double t,double phase,double drive,double pant,double jump,double surprise){
    using namespace pebkac_art;
    double swing=std::sin(phase)*drive;
    double breath=pant*(.8+.2*std::sin(15*t));
    for(int s:{-1,1}){
        double lift=drive*std::max(0.,s*std::cos(phase));
        double x=s*(55+34*swing);
        double y=189+9*drive-lift*34-x*x/542-27*jump;
        curve(p,{s*35.,122},{x-15,151},QPointF(x,y),pebkac_art::ink,48);
        curve(p,{s*35.,122},{x-15,151},QPointF(x,y),fur,36);
        p.save();
        p.translate(x,y);
        p.rotate(swing*s*18);
        foot(p,{0,0},jump*.87,s);
        p.restore();
    }
    p.save();
    p.translate(-9*drive,30*breath-18*drive-12*std::abs(swing)-15*jump);
    p.rotate(-9*drive-7*breath);
    coat(p);
    for(int s:{-1,1}){
        QPointF hand(s*(104-32*drive)+s*70*swing,121-30*s*swing-113*jump);
        pebkac_art::sleeve(p,s,hand);
        paw(p,hand,s*13);
    }
    head(p,t,{-1,breath-.14},std::max(breath,surprise),std::min(1.,.21+.79*drive+breath),-4*swing,false);
    if(pant>0){
        for(int i=0;i<2;i++){
            double fall=std::fmod(t*2.4+i*.5,1.);
            double x=112+43*fall,y=-56+fall*fall*128;
            p.setOpacity(pant*(1-fall));
            face(p,{{x,y-25},{x-9,y},{x+10,y}},aqua);
            disc(p,{x,y},10,aqua);
            disc(p,{x-2,y},4,Qt::white);
        }
    }
    p.restore();
}

inline void console(QPainter &p,double w,QString message,QColor color){
    plate(p,{-w/2,14,w,101},ink);
    plate(p,{-590,20,1180,88},alloy,21);
    plate(p,{-582,27,1164,74},lagoon,16);
    plate(p,{-535,27,1070,74},ink,9);
    for(int side:{-1,1})light(p,{559.*side,64},12,color);
    lettering(p,{-516,27,1032,70},message,46,color);
}

// The lid turns on the hinge beside the familiar Layer 8 switch. Its metal
// rim, acrylic and the catch are separate so the red cap stays visible.
inline void guard(QPainter &p,double angle,double bolt){
    p.save();
    p.translate(-281,594);
    p.rotate(angle);
    plate(p,{-6,-175,360,181},QColor(107,235,255,58),23);
    line(p,ink,20);
    p.drawRoundedRect(QRectF(0,-173,349,174),18,18);
    line(p,aqua,9);
    p.drawRoundedRect(QRectF(0,-173,349,174),18,18);
    face(p,{{105,-164},{152,-164},{58,-9},{14,-9}},QColor(221,254,255,84));
    face(p,{{163,-164},{179,-164},{85,-9},{69,-9}},QColor(221,254,255,84));
    line(p,white,4);
    p.drawLine(23,-160,93,-160);
    p.drawLine(330,-141,330,-93);
    plate(p,{295,-22,48,40},ink,7);
    plate(p,{300,-17,38,28},gold,4);
    plate(p,{310,-12+bolt*17,18,22},ink,4);
    light(p,{319,bolt*17-2},6,bolt>.8?mint:orange);
    p.restore();
    disc(p,{-281,594},25,ink);
    disc(p,{-281,594},17,alloy);
    disc(p,{-281,594},7,ink);
}
}
#endif
