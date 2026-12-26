#ifndef LINXTERM_LAYER8_ART_H
#define LINXTERM_LAYER8_ART_H

#include "pebkac_art.h"

namespace layer8_art {
using namespace support_art;
using bug_art::ease;
using bug_art::seed;
using bug_art::label;
using pebkac_art::arc;
using pebkac_art::curve;

inline const QColor ink(16,15,38),white(255,249,219),gold(255,192,55),mint(87,255,183),
                    red(255,73,70),steel(87,99,139),blue(88,218,255);
inline const QColor bands[]={QColor(255,161,67),QColor(78,213,228),QColor(168,141,255),
                              QColor(93,218,147),QColor(255,126,159),QColor(240,202,87),
                              QColor(70,177,255),QColor(255,84,70)};

inline void disc(QPainter &p,QPointF at,double r,QBrush fill){
    p.setPen(Qt::NoPen);
    p.setBrush(fill);
    p.drawEllipse(at,r,r);
}

inline void light(QPainter &p,QPointF at,double r,QColor c){
    disc(p,at,r+3,ink);
    disc(p,at,r,c);
    c.setAlpha(121);
    halo(p,at,r*2.6,c);
}

inline void stripes(QPainter &p,QRectF box){
    p.save();
    p.setClipRect(box,Qt::IntersectClip);
    p.fillRect(box,ink);
    double y=box.y(),h=box.height();
    for(double x=box.left()-h;x<box.right();x+=h*2.35)
        face(p,{{x,y+h},{x+h,y},{x+h*2,y},{x+h,y+h}},gold);
    p.restore();
}

inline void city(QPainter &p,double w,double h){
    double top=405-h/2;
    plate(p,{-w/2,top,w,h},blend(top,715,QColor(29,27,78),QColor(198,103,136)));
    for(int i=0;i<205;i++)disc(p,{(seed(i)-.5)*w,top+seed(i+10)*(221-top)},1+seed(i+123),white);
    for(int s:{-1,1}){
        for(double j=0;j<w/2;j+=71){
            double x=s*(j+11)-38;
            double y=153+378*seed(int(j)+s);
            plate(p,{x,y,78,405+h/2-y},blend(y,811,QColor(52,48,99),ink));
            plate(p,{x+13,y-28,30,28},QColor(52,48,99));
            for(int i=0;i<3;i++)for(double yy=y+26;yy<405+h/2;yy+=33){
                double n=seed(int(j-yy+17*i));
                plate(p,{x+8+i*23,yy,12,17},n<.64?ink:n<.87?gold:blue,1);
            }
        }
    }
    plate(p,{-608,28,1216,758},ink,12);
    for(int i=0;i<3;i++){
        double x=-592+362*i;
        plate(p,{x,18,159,20},ink,4);
        for(int k=0;k<9;k++)plate(p,{x+9+16*k,22,10,8},steel,2);
    }
    plate(p,{-600,34,1200,16},steel,3);
    plate(p,{-600,777,1200,6},steel,2);
    plate(p,{-593,53,257,716},blend(53,764,QColor(19,22,47),QColor(38,58,88)));
    for(double x:{-562.,-534.,-396.,-368.}){
        plate(p,{x,52,7,717},QColor(67,88,121));
        plate(p,{x,52,2,717},QColor(148,184,203));
    }
    for(double x:{-606.,-342.,583.}){
        plate(p,{x,45,21,728},steel,5);
        plate(p,{x+5,45,4,728},QColor(142,171,195));
        for(int j=0;j<9;j++)disc(p,{x+10,51.+90*j},4,ink);
    }
}

inline void cog(QPainter &p,QPointF at,double rotation,QColor color,double r){
    p.save();
    p.translate(at);
    p.rotate(rotation);
    for(int i=0;i<10;i++){
        p.rotate(36);
        plate(p,{-r*.14,-r*1.15,r*.28,.38*r},color,1);
    }
    disc(p,{0,0},r*.9,color);
    disc(p,{0,0},r*.61,ink);
    for(int i=0;i<3;i++){
        p.rotate(120);
        plate(p,{-2,-r*.64,4,r*.64},color);
    }
    disc(p,{0,0},4,white);
    p.restore();
}

inline void terminal(QPainter &p,double x,QColor color){
    plate(p,{x-37,-27,74,51},steel,6);
    plate(p,{x-32,-22,64,40},ink,4);
    plate(p,{x-23,24,46,6},color,2);
    label(p,{x-30,-22,60,40},25,color,">_");
}

// Each OSI layer has its own working miniature. The position of each moving
// part depends only on scene time, so a stopped floor stays perfectly still.
inline void machine(QPainter &p,int floor,double t){
    const QColor c=bands[floor-1];
    const double f=std::fmod(t*.79,1.);
    if(floor==1){
        for(int side:{-1,1}){
            double x=side*201.;
            plate(p,{x-31,-27,62,54},steel,7);
            for(int i=0;i<6;i++)plate(p,{x-22+8*i,-22,5,44},gold,2);
        }
        QPainterPath wave;
        for(int i=0;i<=108;i++){
            QPointF pt(-170+340*i/108.,19*std::sin(i*.26-t*7));
            if(i)wave.lineTo(pt);else wave.moveTo(pt);
        }
        line(p,c,5);p.drawPath(wave);
        line(p,white,1.8);p.drawPath(wave);
    }else if(floor==2){
        for(int i=0;i<9;i++){
            double x=-233+52*i;
            plate(p,{x,-17,45,34},steel,8);
            plate(p,{x+5,-12,35,24},ink,5);
            if(i<8)plate(p,{x+34,-4,29,8},c,3);
        }
        light(p,{-217+421*f,0},8,white);
    }else if(floor==3){
        for(int s:{-1,1}){
            QPolygonF path{{-214,0},{-105,s*23.},{103,s*23.},{214,0}};
            line(p,steel,6);p.drawPolyline(path);
            for(auto pt:path)disc(p,pt,8,c);
            double a=std::fmod(f+(s+1)*.21,1.)*3;
            int i=int(a);
            light(p,path[i]+(path[i+1]-path[i])*(a-i),7,white);
        }
    }else if(floor==4){
        plate(p,{-236,9,472,20},steel,8);
        for(int i=0;i<20;i++){
            double x=-224.+i*23;
            disc(p,{x,19},7,ink);
            disc(p,{x+3*std::sin(13*t),19+3*std::cos(13*t)},2,c);
        }
        for(int i=0;i<6;i++){
            double x=-223+74*(i+f);
            plate(p,{x,-26,47,33},c,3);
            plate(p,{x+19,-26,9,33},white);
            plate(p,{x+4,-6,10,7},ink,1);
        }
    }else if(floor==5){
        terminal(p,-188,c);
        terminal(p,188,c);
        for(int s:{-1,1}){
            plate(p,{-130,s*11.-2,260,4},steel,2);
            double x=s*(238*f-119);
            plate(p,{x-27,s*11.-10,54,20},c,9);
            for(int i=-1;i<=1;i++)disc(p,{x+i*11,s*11.},3,ink);
        }
    }else if(floor==6){
        label(p,{-235,-26,146,52},26,c,"01000001");
        cog(p,{-25,1},t*83,c,24);
        cog(p,{20,3},-t*83,steel,20);
        for(int i=0;i<3;i++){
            double y=6*std::sin(t*4+i);
            plate(p,{78.+52*i,y-21,42,42},bands[i+1],8);
            lettering(p,{78.+52*i,y-21,42,42},QString(QChar('A'+i)),27,ink);
        }
    }else{
        for(int i=0;i<3;i++){
            double x=i*150.-203;
            plate(p,{x,-29,112,58},steel,5);
            plate(p,{x+3,-17,106,42},ink,4);
            for(int k=0;k<3;k++)disc(p,{x+8+9*k,-23},2.5,bands[k+3]);
            if(i==0)label(p,{x+5,-14,102,36},23,c,std::fmod(t,1.)>.5?"> _":">");
            if(i==1)for(int j=0;j<9;j++){
                double dy=18+12*std::sin(t*4+j*1.2);
                plate(p,{x+10+j*11,20-dy,7,dy},bands[j%7],2);
            }
            if(i==2)for(int j=0;j<3;j++)plate(p,{x+12,-9.+j*11,52+25*std::sin(t*2+j),6},c,2);
        }
    }
}

inline void toolbox(QPainter &p){
    plate(p,{-23,-49,46,26},ink,6);
    plate(p,{-14,-41,28,12},steel,4);
    plate(p,{-54,-35,108,62},ink,9);
    plate(p,{-48,-30,96,51},blend(-32,19,QColor(240,73,55),QColor(161,43,45)),6);
    plate(p,{-52,-15,104,6},ink);
    for(double x:{-34.,24.})plate(p,{x,-20,10,17},gold,2);
    line(p,white,4);
    p.drawLine(-9,14,9,0);
    disc(p,{10,-1},5,white);
}

inline void glove(QPainter &p,QPointF at,double tilt=0){
    p.save();
    p.translate(at);
    p.rotate(tilt);
    plate(p,{-22,-17,44,37},ink,12);
    plate(p,{-17,-13,34,28},white,10);
    for(int i=0;i<3;i++)plate(p,{-13.+10*i,-12,7,12},QColor(238,215,179),3);
    disc(p,{-15,-7},10,ink);
    disc(p,{-14,-7},6,white);
    p.restore();
}

// Feet at the origin. Keep the helmet lamp and the beetle's eyes separate
// so he can turn to the viewer before he swings the stamp.
inline void engineer(QPainter &p,double t,int look,double walk,bool shocked,bool box,double tilt){
    p.save();
    const double stride=walk*std::sin(t*24);
    p.translate(0,-6*std::abs(stride));
    for(int s:{-1,1}){
        double y=-15+11*stride*s;
        plate(p,{s*34.-21,y,45,19},ink,8);
        plate(p,{s*34.-17,y+4,36,8},gold,4);
    }
    p.save();
    p.rotate(tilt);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    int blink=std::fmod(t+.57,4.1)<.115?3:0;
    p.drawImage(QRectF(-87,-150,174,151),bug_art::beetle(0,int(t*8)%3-1,shocked,look,blink));
    if(t>25.1){
        line(p,ink,5);
        p.drawLine(-36,-102,-7,-99);
        p.drawLine(5,-99,34,-110);
    }
    p.translate(0,-arc(19.96,20.68,t)*32);
    line(p,ink,5);
    p.setBrush(blend(-166,-105,QColor(255,232,109),QColor(239,139,19)));
    p.drawChord(QRectF(-67,-169,134,117),0,180*16);
    plate(p,{-79,-123,158,23},ink,9);
    plate(p,{-74,-119,148,14},gold,6);
    plate(p,{-16,-174,32,60},ink,6);
    plate(p,{-11,-170,22,51},gold,4);
    disc(p,{0,-137},22,ink);
    disc(p,{0,-137},16,steel);
    light(p,{0,-137},11,t<19.96?white:red);
    p.restore();
    if(box){
        p.save();
        p.translate(-84,-22);
        p.rotate(10*stride);
        toolbox(p);
        p.restore();
    }
    glove(p,{-80,-49+6*stride},-16);
    if(t<25.55)glove(p,{77,-46-9*stride},14);
    p.restore();
}

// The same spring-loaded button appears on the eighth floor and at the
// edge of the restored picture. Its origin is the top of the metal base.
inline void button(QPainter &p,double down){
    plate(p,{-169,19,338,131},ink,24);
    plate(p,{-161,26,322,116},blend(20,134,QColor(123,141,165),QColor(48,53,79)),17);
    stripes(p,{-154,119,308,14});
    plate(p,{-152,44,304,65},ink,11);
    lettering(p,{-141,49,282,54},"DO NOT PRESS",34,gold);
    for(double x:{-145.,145.})disc(p,{x,33},5,ink);
    plate(p,{-137,-6,274,45},ink,21);
    plate(p,{-127,2,254,23},steel,12);
    p.save();
    p.translate(0,31*down);
    plate(p,{-90,-58,180,70-31*down},ink,9);
    for(int i=0;i<3;i++)plate(p,{-73,-34.+i*13*(1-down),146,7},steel,3);
    halo(p,{0,-93},158,QColor(255,42,25,int(97+103*down)));
    plate(p,{-119,-105,238,92},ink,44);
    plate(p,{-111,-98,222,77},blend(-97,-21,QColor(255,42,28),QColor(139,19,42)),36);
    plate(p,{-104,-96,208,56},blend(-96,-39,QColor(255,111,75),QColor(254,31,38)),28);
    plate(p,{-77,-87,102,10},QColor(255,195,158),5);
    disc(p,{41,-82},5,white);
    p.restore();
}

inline void sparks(QPainter &p,QPointF at,double age,int count){
    if(age<=0 || age>=1.14)return;
    p.save();
    p.translate(at);
    p.setOpacity(1-ease(.47,1.14,age));
    for(int i=0;i<count;i++){
        double f=seed(i+58)*6.2831853;
        double speed=118+309*seed(i);
        QPointF v(std::cos(f)*speed,std::sin(f)*speed-220);
        QPointF tip=v*age+QPointF(0,515*age*age);
        QPointF tail=tip-(v+QPointF(0,1030*age))*(.026+seed(i+39)*.053);
        line(p,i%2?gold:QColor(253,110,53),4+4*seed(i+131));
        p.drawLine(tail,tip);
        line(p,white,2);
        p.drawLine(tail,tip);
    }
    p.restore();
}

inline void arm(QPainter &p,QPointF shoulder,QPointF paw){
    QPointF mid=(shoulder+paw)*.5+QPointF(0,60);
    curve(p,shoulder,mid,paw,ink,53);
    curve(p,shoulder,mid,paw,pebkac_art::fur,40);
    curve(p,shoulder,mid,paw+QPointF(0,7),QColor(255,189,114),16);
    p.save();
    p.translate(paw);
    p.scale(1.52,1.52);
    pebkac_art::paw(p,{0,0},-14);
    p.restore();
}

// Nobody's arm grows to reach something: whoever wants it goes there, in a
// few hops, and comes back. `go` runs from 0 to 1 on the way there.
inline QPointF hops(double go,QPointF way,int count,double high=17){
    return way*go-QPointF(0,high*std::abs(std::sin(go*count*3.14159265)));
}

// The user, but for the paw at the left, which `arm` draws from (-80,87).
inline void user(QPainter &p,double t,QPointF at,QPointF look,double blush,double tilt){
    p.save();
    p.translate(at);
    p.scale(1.21,1.21);
    pebkac_art::coat(p);
    pebkac_art::sleeve(p,1,{94,97});
    pebkac_art::foot(p,{-56,172},1,-1);
    pebkac_art::foot(p,{56,172},1,1);
    pebkac_art::head(p,t,look,0,blush,tilt,false);
    pebkac_art::paw(p,{94,97},14);
    p.restore();
}

inline void operatorDesk(QPainter &p,double t){
    double press=ease(19.77,19.99,t)*(1-ease(20.38,20.64,t));
    double reach=ease(18.21,18.84,t)*(1-ease(20.6,20.93,t));
    double hesitate=arc(18.88,19.58,t);
    QPointF step=hops(ease(17.49,18.52,t)*(1-ease(20.7,21.5,t)),{-112,0},3);
    int look=t<18.85?-1:t<19.62?0:-1;
    user(p,t,QPointF(284,377)+step,{look*.87,t<18.85?.52:.01},.24+press*.5,
         -8+13*hesitate+6*press);
    p.save();
    p.translate(-54,483);
    button(p,press);
    p.restore();
    QPointF paw=QPointF(169,481)+step;
    paw+=(QPointF(8+15*hesitate,351-14*hesitate+36*press)-paw)*reach;
    arm(p,QPointF(204,464)+step,paw);
    if(t>19.96){
        sparks(p,{-157,412},t-19.96,26);
        sparks(p,{53,413},t-19.98,22);
    }
}

inline QImage impression(){
    QImage image(1376,438,QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.scale(2,2);
    p.translate(344,109);
    p.setRenderHint(QPainter::Antialiasing);
    QColor color(176,35,45);
    line(p,color,10);
    p.drawRoundedRect(QRectF(-334,-98,668,196),13,13);
    line(p,color,3);
    p.drawRoundedRect(QRectF(-322,-86,644,172),6,6);
    lettering(p,{-310,-86,620,98},"LAYER 8 FAILURE",76,color);
    plate(p,{-299,10,598,4},color);
    lettering(p,{-300,18,600,59},"Not covered by the warranty.",38,color,false);
    p.setCompositionMode(QPainter::CompositionMode_DestinationOut);
    for(int i=0;i<5600;i++){
        double x=688*seed(i)-344,y=218*seed(i+883)-109;
        p.fillRect(QRectF(x,y,.6+seed(i+417)*5,1.5),QColor(0,0,0,89+i%161));
    }
    p.end();
    return image;
}

// View of the back of the stamp as the beetle drives it into the glass.
inline void stamp(QPainter &p){
    plate(p,{-351,-111,702,222},ink,19);
    plate(p,{-343,-102,686,202},QColor(152,39,43),17);
    plate(p,{-337,-97,674,176},ink,17);
    plate(p,{-328,-89,656,155},blend(-88,62,QColor(255,204,127),QColor(159,74,41)),12);
    for(int j=0;j<7;j++){
        double y=-72.+j*21;
        curve(p,{-306,y},{-62,y+11*std::sin(j*4.)},{307,y+3},QColor(147,67,39,92),3);
    }
    for(double x:{-292.,292.}){
        disc(p,{x,-9},18,ink);
        disc(p,{x,-9},12,gold);
        line(p,ink,5);
        p.drawLine(QPointF(x-6,-3),QPointF(x+6,-15));
    }
    plate(p,{-102,-217,204,238},ink,45);
    plate(p,{-91,-199,182,209},blend(-188,9,QColor(120,27,42),QColor(247,64,42)),37);
    plate(p,{-157,-295,314,149},ink,71);
    plate(p,{-146,-285,292,129},blend(-286,-156,QColor(255,112,66),QColor(176,19,40)),63);
    plate(p,{-101,-265,138,17},QColor(255,209,147),9);
    lettering(p,{-122,-239,244,68},"IT SUPPORT",33,white);
}
}
#endif
