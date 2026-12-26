#ifndef LINXTERM_FUBAR_ART_H
#define LINXTERM_FUBAR_ART_H

#include "layer8_art.h"
#include "picnic_art.h"

namespace fubar_art {
using namespace support_art;
using bug_art::ease;
using bug_art::seed;
using pebkac_art::arc;
using pebkac_art::curve;
using layer8_art::ink;
using layer8_art::gold;
using layer8_art::red;
using layer8_art::white;
using layer8_art::mint;
using layer8_art::blue;
using layer8_art::steel;
using layer8_art::disc;
using layer8_art::light;
using layer8_art::stripes;
using layer8_art::glove;

inline void star(QPainter &p,QPointF at,double size){
    if(size<=0)return;
    p.save();
    p.translate(at);
    p.scale(size,size);
    face(p,{{0,-25},{5,-6},{20,0},{5,6},{0,25},{-5,6},{-20,0},{-5,-6}},white,ink,2);
    p.restore();
}

// A brass screw with a slotted head. The same one rolls back into view
// when the last construction crew leaves.
inline void screw(QPainter &p,QPointF at,double angle,double shine){
    p.save();
    p.translate(at);
    p.rotate(angle);
    plate(p,{-26,-10,56,20},ink,5);
    plate(p,{-25,-6,50,12},gold,3);
    face(p,{{22,-8},{38,0},{22,8}},gold,ink,4);
    for(int x=-8;x<=19;x+=8){
        line(p,ink,6);
        p.drawLine(x,-10,x-5,10);
        line(p,white,2);
        p.drawLine(x,-8,x-4,7);
    }
    plate(p,{-33,-20,21,40},ink,7);
    plate(p,{-29,-16,13,32},gold,4);
    plate(p,{-29,-12,12,7},white,2);
    plate(p,{-33,-3,11,6},ink,1);
    p.restore();
    if(shine>0){
        star(p,at+QPointF(31,-32),shine);
        star(p,at+QPointF(-32,-45),shine*.63);
    }
}

inline void soot(QPainter &p,QPointF at,double r){
    for(int i=0;i<11;i++)disc(p,at+QPointF(seed(i)-.5,seed(i+91)-.5)*r,r*(.075+.17*seed(i+41)),QColor(24,15,29,161));
}

inline void fireHat(QPainter &p){
    line(p,ink,7);
    p.setBrush(blend(-177,-111,QColor(255,95,47),QColor(170,29,47)));
    p.drawChord(QRectF(-65,-174,130,125),0,180*16);
    plate(p,{-80,-121,160,20},ink,8);
    plate(p,{-75,-118,150,11},red,6);
    plate(p,{-51,-132,102,8},gold,2);
    face(p,{{-19,-153},{0,-160},{19,-153},{15,-123},{0,-112},{-15,-123}},gold,ink,4);
    lettering(p,{-16,-157,32,39},"8",23,ink);
}

// Feet at the origin. Keep the broom hand independent of the blinking sprite.
inline void beetle(QPainter &p,double t,int look,bool shock,double walk,bool hat=false,bool dirty=false){
    p.save();
    double step=walk*std::sin(22*t);
    p.translate(0,-9*std::abs(step));
    for(int s:{-1,1}){
        double y=s*step*13;
        plate(p,{s*32.-8,-33,16,26+y},ink,4);
        plate(p,{s*32.-21,y-14,45,19},ink,7);
        plate(p,{s*32.-16,y-10,35,9},gold,3);
    }
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    bool blink=std::fmod(t+1.27,3.65)<.102 || (t>41.26 && t<41.67);
    p.drawImage(QRectF(-91,-166,182,159),bug_art::beetle(0,int(t*6)%3-1,shock,look,blink?3:0));
    if(hat)fireHat(p);
    if(dirty){
        soot(p,{-49,-46},41);
        soot(p,{24,-137},42);
        soot(p,{54,-55},25);
    }
    glove(p,{-74,-39+step*8},-17);
    p.restore();
}

inline void hamster(QPainter &p,double t,double look,double shock,double tilt,bool dirty=false,bool lifting=false){
    pebkac_art::coat(p);
    if(!lifting)pebkac_art::sleeve(p,1,{97,119});
    for(int side:{-1,1})pebkac_art::foot(p,{side*57.,181},1,side);
    pebkac_art::head(p,t,{look,shock>.1?-.11:.42},shock,.19,tilt,false);
    if(!lifting)pebkac_art::paw(p,{97,119},11);
    if(dirty){
        soot(p,{-87,43},45);
        soot(p,{65,-69},52);
        soot(p,{90,43},34);
    }
}

inline void broom(QPainter &p,QPointF base,QPointF brush,double push){
    QPointF top=brush+QPointF(-142-87*push,-274+54*push);
    QPointF grip=brush+(top-brush)*.65;
    QPointF elbow=(base+grip)*.5+QPointF(22,56);
    curve(p,base,elbow,grip,ink,43);
    curve(p,base,elbow,grip,QColor(124,206,51),28);
    line(p,ink,25);
    p.drawLine(top,brush);
    line(p,QColor(210,116,61),14);
    p.drawLine(top,brush);
    line(p,QColor(255,202,125),4);
    p.drawLine(top+QPointF(3,0),brush+QPointF(3,0));
    p.save();
    p.translate(brush);
    face(p,{{-26,-50},{21,-50},{43,-4},{-51-29*push,0}},gold,ink,7);
    for(int i=-3;i<=3;i++)curve(p,{i*6.,-44},{i*10.,-17},{i*12.-17*push,-4},QColor(166,88,36),4);
    plate(p,{-36,-63,63,26},ink,8);
    plate(p,{-31,-58,53,16},red,5);
    p.restore();
    p.save();
    p.translate(grip);
    p.scale(1.56,1.56);
    glove(p,{0,0},-28);
    p.restore();
}

inline QImage worker(int phase){
    QImage im=picnic_art::ant(phase,true);
    QPainter p(&im);
    p.setRenderHint(QPainter::Antialiasing);
    p.translate(74,28);
    line(p,ink,4);
    p.setBrush(gold);
    p.drawChord(QRectF(-20,-18,40,38),0,180*16);
    plate(p,{-22,-3,50,9},ink,4);
    plate(p,{-20,-1,46,5},gold,2);
    plate(p,{-3,-18,6,14},white,2);
    return im;
}

inline void workshop(QPainter &p,QRectF bounds){
    plate(p,bounds,blend(bounds.top(),bounds.bottom(),QColor(24,20,51),QColor(100,43,54)));
    for(int s:{-1,1}){
        for(double x=0;x<bounds.width()/2+150;x+=139){
            plate(p,{s*x-17,bounds.top(),34,bounds.height()},ink);
            plate(p,{s*x-12,bounds.top(),20,bounds.height()},QColor(72,62,93));
            for(double y=bounds.top()+17;y<bounds.bottom();y+=65)disc(p,{s*x,y},5,ink);
        }
    }
    for(double y:{171.,570.}){
        plate(p,{bounds.left(),y,bounds.width(),35},ink);
        plate(p,{bounds.left(),y+6,bounds.width(),15},steel);
    }
    for(int i=0;i<8;i++){
        double x=315*std::sin(i*1.2);
        QPointF a(x,bounds.top()),b(470*std::cos(i*3.61),bounds.top());
        QPointF m((a.x()+b.x())/2,401+420*seed(i));
        curve(p,a,m,b,ink,20);
        curve(p,a,m,b,i%2?QColor(142,59,70):steel,8);
    }
    halo(p,{294,474},585,QColor(255,95,27,152));
}

inline void burstPipe(QPainter &p,double t){
    double running=ease(8.47,9.29,t)*(1-ease(16.06,18.6,t));
    if(running<=0)return;
    p.save();
    p.translate(-440,240);
    p.setOpacity(running);
    for(int i=0;i<3;i++)
        curve(p,{-661,-80},{-10,-74},{0,65},
              i==0?ink:i==1?steel:blue,i==0?106:i==1?85:24);
    plate(p,{-63,27,125,40},ink,8);
    plate(p,{-55,35,110,22},steel,4);
    // The stream accelerates downwards into a spray of separate droplets.
    for(int i=0;i<9;i++){
        QPainterPath stream;
        stream.moveTo(-36.+i*9,65);
        for(int k=1;k<=20;k++){
            double u=k*.05;
            stream.lineTo(-36+i*9+(128+i*14)*u+u*19*std::sin(k*.5-t*6+i),65+u*u*415);
        }
        line(p,i%2?QColor(26,140,214):QColor(79,221,248),26);
        p.drawPath(stream);
    }
    for(int i=0;i<55;i++){
        double a=std::fmod(seed(i)+t*1.36,1.);
        QPointF q(-41+79*seed(i+43)+a*(57+252*seed(i+211)),67+460*a*a);
        disc(p,q,3+5*seed(i+90),i%3?white:blue);
    }
    p.restore();
}

inline void wires(QPainter &p,double t){
    double enter=ease(8.19,9.16,t);
    p.save();
    p.translate(0,-486*(1-enter));
    QPointF end(316+44*std::sin(t*5),403+19*std::sin(t*10));
    for(int i=0;i<2;i++){
        curve(p,{813,111},{457,65},end,i?gold:ink,i?24:40);
    }
    p.save();
    p.translate(end);
    p.rotate(11+8*std::sin(t*5));
    plate(p,{-68,-53,136,62},ink,9);
    plate(p,{-61,-46,122,47},gold,6);
    lettering(p,{-55,-48,110,46},"DNS",33,ink);
    for(int s:{-1,1})curve(p,{s*11.,7},{s*16.,26},{s*37.,30},gold,7);
    p.restore();
    if(t>=9.35 && t<16.45){
        for(int i=0;i<13;i++)layer8_art::sparks(p,end+QPointF(-29,29),t-9.35-i*.5,14);
        halo(p,end+QPointF(-11,40),128,QColor(255,157,51,int(172+69*std::sin(t*25))));
    }
    p.restore();
}

inline void modem(QPainter &p,double t){
    p.save();
    p.translate(-45,172-393*(1-ease(8.6,9.56,t))+18*arc(9.56,10.04,t));
    p.rotate(-5+3*std::sin(t*3));
    for(int s:{-1,1}){
        line(p,ink,13);
        p.drawLine(s*168,-72,s*168,-530);
    }
    plate(p,{-211,-81,422,165},ink,18);
    plate(p,{-202,-72,404,147},steel,13);
    plate(p,{-189,-56,378,87},ink,9);
    lettering(p,{-184,-56,368,86},t<10.11?"CONNECTING":"NO CARRIER",49,t<10.11?mint:red);
    for(int i=0;i<7;i++)light(p,{-141.+46*i,52},7,i==int(t*10)%7?gold:t<10.11?mint:red);
    p.restore();
}

inline void extinguisher(QPainter &p,double t){
    p.save();
    p.translate(115,-51);
    p.rotate(-18+5*std::sin(14*t));
    plate(p,{-33,-38,66,87},ink,18);
    plate(p,{-27,-32,54,74},red,16);
    plate(p,{-25,-9,50,25},white,3);
    lettering(p,{-21,-9,42,25},"SOS",17,ink);
    plate(p,{-10,-58,57,18},ink,3);
    face(p,{{37,-58},{73,-74},{73,-33},{37,-40}},steel,ink,5);
    glove(p,{-28,7},-27);
    for(double when:{12.14,12.87,13.48}){
        double age=t-when;
        int amount=when<13?7:52;
        if(age<0 || age>2.48)continue;
        for(int j=0;j<amount;j++){
            double u=age-.019*j;
            if(u<0 || u>1.28)continue;
            double x=79+(when<13?122:352)*u*(.7+.5*seed(j));
            double y=-53+81*u*u+u*134*(seed(j+46)-.5);
            p.setOpacity(1-ease(.36,1.28,u));
            disc(p,{x,y},(4+u*29)*(1+.5*seed(j)),j%3?white:blue);
        }
    }
    p.restore();
}

inline void printer(QPainter &p,double t){
    plate(p,{-225,-80,450,185},ink,27);
    plate(p,{-217,-72,434,166},blend(-73,91,QColor(251,235,195),QColor(179,168,143)),21);
    plate(p,{-188,-59,376,47},ink,11);
    plate(p,{-177,-48,354,23},steel,7);
    plate(p,{-209,4,418,79},white,12);
    plate(p,{-176,18,254,49},ink,5);
    lettering(p,{-166,17,233,49},"SYSTEM LOG",28,mint);
    for(int i=0;i<3;i++)light(p,{106.+33*i,42},9,i==int(t*10)%3?gold:steel);
    plate(p,{-163+273*std::abs(std::sin(t*8)),-49,54,24},gold,5);
}

inline void holes(QPainter &p,QRectF r,double step){
    for(double y=r.top()+step*.6;y<r.bottom();y+=step){
        for(int s:{-1,1})disc(p,{r.center().x()+s*(r.width()/2-step*.52),y},step*.2,QColor(78,57,70));
    }
}

inline QImage page(int i){
    QImage im(166,110,QImage::Format_ARGB32_Premultiplied);
    im.fill(Qt::transparent);
    QPainter p(&im);
    p.setRenderHint(QPainter::Antialiasing);
    plate(p,{0,0,166,110},ink,5);
    plate(p,{3,3,160,104},i%2?white:QColor(229,217,186),4);
    holes(p,{4,5,158,97},13);
    lettering(p,{17,4,132,33},QString("ERROR %1").arg(18+i),21,QColor(166,40,44));
    for(int j=0;j<6;j++){
        plate(p,{22,39.+10*j,52+66*seed(7*i+j),4},steel,1);
    }
    return im;
}
}
#endif
