#ifndef LINXTERM_PEBKAC_ART_H
#define LINXTERM_PEBKAC_ART_H

#include "support_art.h"

namespace pebkac_art {
using namespace support_art;
using bug_art::ease;
using bug_art::seed;

inline const QColor ink(40,25,38),paper(255,235,188),gold(255,189,79),teal(25,108,108);
inline const QColor fur(229,140,62),cream(255,236,192),rose(245,138,129);

inline double arc(double a,double b,double t){
    double f=std::clamp((t-a)/(b-a),0.,1.);
    return 4*f*(1-f);
}

inline void ellipse(QPainter &p,QPointF at,double rx,double ry,QBrush fill,double stroke=0){
    if(stroke>0)line(p,ink,stroke);
    else p.setPen(Qt::NoPen);
    p.setBrush(fill);
    p.drawEllipse(at,rx,ry);
}

inline void curve(QPainter &p,QPointF a,QPointF b,QPointF c,QColor pen,double size){
    QPainterPath path(a);
    path.quadTo(b,c);
    line(p,pen,size);
    p.drawPath(path);
}

// The clues and the underside of the detective's feet share one silhouette.
inline void print(QPainter &p,QPointF at,double s,double angle,QColor color){
    p.save();
    p.translate(at);
    p.rotate(angle);
    p.scale(s,s);
    ellipse(p,{0,6},12,8,color);
    for(int i:{-3,-1,1,3})
        ellipse(p,{4.5*i,std::abs(i)*3.-15},3.85,i*i==1?6:5,color);
    p.restore();
}

inline void lamp(QPainter &p){
    for(QColor c:{ink,QColor(182,115,53)}){
        line(p,c,c==ink?19:10);
        p.drawLine(-525,340,-583,203);
        p.drawLine(-583,203,-507,121);
    }
    for(auto pt:{QPointF(-583,203),QPointF(-507,121)})
        ellipse(p,pt,13,13,gold,5);
    ellipse(p,{-525,345},43,11,teal,6);
    p.save();
    p.translate(-502,128);
    p.rotate(-26);
    plate(p,{-22,-18,44,40},ink,10);
    face(p,{{-27,0},{27,0},{62,58},{-62,58}},teal,ink,6);
    plate(p,{-61,48,122,9},QColor(47,174,144),4);
    ellipse(p,{0,59},64,13,gold,5);
    ellipse(p,{0,60},53,10,cream);
    halo(p,{0,75},97,QColor(255,201,91,115));
    p.restore();
}

// Cache the room once. The real picture is painted into the monitor separately.
inline void office(QPainter &p,double w,double h,QRectF screen){
    const double top=405-h/2,bottom=405+h/2;
    plate(p,{-w/2,top,w,h},blend(top,564,QColor(23,24,49),QColor(56,84,92)));
    for(double x=-w/2;x<w/2;x+=40)plate(p,{x,top,4,576-top},QColor(125,175,151,23));
    // Brass-framed window overlooking a midnight skyline.
    plate(p,{82,-40,510,415},ink,12);
    plate(p,{91,-40,492,402},QColor(166,110,67),6);
    plate(p,{102,-40,470,389},blend(-30,333,QColor(22,40,79),QColor(84,168,178)));
    halo(p,{450,116},97,QColor(245,243,170,110));
    ellipse(p,{450,116},43,43,QColor(246,236,180));
    for(int i=0;i<38;i++)ellipse(p,{116+445*seed(i),14+163*seed(i+87)},1.7,1.7,paper);
    for(int i=0;i<10;i++){
        double x=102+i*47.,y=172+seed(i+2)*114;
        plate(p,{x,y,47,349-y},i%2?QColor(37,62,84):QColor(29,47,76));
        for(double yy=y+12;yy<334;yy+=23)for(int j=0;j<2;j++)
            plate(p,{x+9+j*19,yy,9,12},seed(i*45+j+int(yy))<.34?gold:QColor(65,110,130),1);
    }
    for(double x:{248.,414.})plate(p,{x,0,11,349},ink);
    for(int i=0;i<4;i++){
        plate(p,{82,i*21.-9,509,18},ink,3);
        plate(p,{83,i*21.-7,507,7},QColor(99,79,82),3);
    }
    plate(p,{68,348,536,26},ink,5);
    plate(p,{72,349,528,9},QColor(175,115,74),3);
    for(int i=0;i<3;i++){
        double x=174+i*122.,y=116+seed(3+i)*56;
        for(double offset:{0.,12.}){
            line(p,QColor(166,227,231,88),5);
            p.drawLine(QPointF(x+offset,y),QPointF(x+offset+24,y-36));
        }
    }
    // Wide floorboards converge towards the skirting board.
    plate(p,{-w/2,513,w,68},ink);
    plate(p,{-w/2,518,w,47},QColor(99,65,61));
    plate(p,{-w/2,519,w,6},QColor(202,125,74));
    plate(p,{-w/2,575,w,bottom-575},blend(575,bottom,QColor(146,80,53),QColor(80,46,57)));
    for(double x=0;x<w/2+142;x+=137)for(int sign:{-1,1}){
        line(p,QColor(52,31,42,157),4);
        p.drawLine(QPointF(sign*x,575),QPointF(sign*x*(1+(bottom-575)/454),bottom));
    }
    for(double y=612;y<bottom;y+=(y-512)*.46){
        plate(p,{-w/2,y,w,4},QColor(46,32,49,142));
        plate(p,{-w/2,y+4,w,3},QColor(249,176,94,69));
    }
    // Desk and drawers.
    ellipse(p,{-292,585},360,24,QColor(29,19,39,113));
    plate(p,{-562,392,588,175},ink,9);
    plate(p,{-553,402,570,146},blend(398,550,QColor(71,42,49),QColor(117,70,53)));
    for(int i=0;i<2;i++){
        double x=i?-131:-559;
        plate(p,{x,396,149,191},ink,6);
        for(int j=0;j<3;j++){
            double y=409+j*58.;
            plate(p,{x+7,y,135,51},QColor(162,85,51),4);
            plate(p,{x+9,y+2,131,5},QColor(221,133,67),2);
            plate(p,{x+46,y+20,56,15},ink,6);
            plate(p,{x+49,y+19,50,9},gold,4);
        }
    }
    plate(p,{-610,366,684,49},ink,10);
    plate(p,{-604,368,672,38},QColor(139,66,44),7);
    face(p,{{-570,313},{39,313},{72,380},{-610,380}},
         blend(315,380,QColor(175,92,52),QColor(249,172,79)),ink,6);
    plate(p,{-604,382,670,6},gold,3);
    plate(p,{-312,252,86,86},ink,12);
    plate(p,{-304,288,70,48},QColor(70,76,85),8);
    plate(p,{-376,318,211,17},ink,7);
    plate(p,{-370,322,199,6},QColor(104,117,112),3);
    plate(p,screen.adjusted(-15,-15,15,25),ink,16);
    plate(p,screen.adjusted(-9,-10,9,19),QColor(71,77,92),13);
    plate(p,screen.adjusted(-4,-4,4,5),ink,5);
    ellipse(p,{screen.right()-11,screen.bottom()+12},4,4,QColor(120,255,171));
    // Keys and a long ivory space bar.
    face(p,{{-404,335},{-143,335},{-121,374},{-424,374}},ink,ink,6);
    for(int row=0;row<3;row++){
        for(int key=0;key<14;key++){
            if(row==2 && key>3 && key<10)continue;
            double dx=18.6+row;
            double x=-273+(key-7)*dx,y=337+12*row;
            plate(p,{x,y,row==2&&key==3?dx*7-2:dx-2,10},key==13?gold:cream,2);
            plate(p,{x+4,y+3,5,2},QColor(135,102,84),1);
        }
    }
    ellipse(p,{-69,352},23,15,paper,4);
    line(p,ink,3);
    p.drawLine(-69,337,-69,347);
    lamp(p);
    face(p,{{-526,201},{-421,145},{-148,380},{-595,380}},QColor(255,212,100,43));
    halo(p,{-371,353},265,QColor(255,192,74,83));
}

inline void chair(QPainter &p,double x,double tilt,double sink,double travel,bool shadow=true){
    p.save();
    p.translate(x,0);
    if(shadow)ellipse(p,{0,687},186,21,QColor(26,15,27,125));
    plate(p,{-26,478,52,171},ink,9);
    plate(p,{-17,536,34,92},QColor(164,171,163),5);
    plate(p,{-14,542,8,84},paper,3);
    plate(p,{-20,600,40,46},QColor(52,53,70),5);
    for(int i:{-2,2,-1,1}){
        double xx=i*73.,y=665+(2-std::abs(i))*18.;
        curve(p,{0,627},{xx*.77,611},{xx,y-11},ink,22);
        curve(p,{0,624},{xx*.77,609},{xx,y-12},QColor(77,79,92),11);
        ellipse(p,{xx,y},21,21,ink,4);
        ellipse(p,{xx,y},13,13,QColor(112,128,133));
        ellipse(p,{xx+7*std::cos(travel/21),y+7*std::sin(travel/21)},4,4,paper);
    }
    p.translate(0,501+sink);
    p.rotate(tilt);
    plate(p,{-35,-154,70,158},ink,9);
    plate(p,{-145,-305,290,264},ink,61);
    plate(p,{-137,-297,274,247},blend(-295,-56,QColor(44,155,148),QColor(15,69,89)),55);
    plate(p,{-119,-279,238,209},QColor(24,89,102),43);
    plate(p,{-114,-274,228,200},blend(-277,-65,QColor(49,141,140),QColor(25,103,120)),41);
    for(int s:{-1,1}){
        for(double y:{-224.,-137.}){
            ellipse(p,{s*61.,y},10,10,QColor(22,74,85));
            ellipse(p,{s*61.,y-3},7,7,QColor(46,119,128));
        }
        curve(p,{s*93.,25},{s*177.,29},{s*166.,-64},ink,24);
        plate(p,{s*161.-38,-84,76,27},ink,12);
        plate(p,{s*161.-33,-80,66,12},QColor(97,109,124),6);
    }
    plate(p,{-157,-34,314,73},ink,32);
    plate(p,{-149,-27,298,53},blend(-27,24,QColor(78,179,159),QColor(22,92,105)),26);
    plate(p,{-134,3,268,5},QColor(16,78,93),2);
    p.restore();
}

// Plaid deerstalker with tied flaps, short brim and a brass button.
inline void cap(QPainter &p){
    p.save();
    p.translate(0,-67);
    p.rotate(-6);
    QPainterPath crown;
    crown.moveTo(-90,-1);
    crown.cubicTo(-90,-109,86,-109,90,-1);
    crown.quadTo(6,-21,-90,-1);
    line(p,ink,7);
    p.setBrush(blend(-86,0,QColor(220,151,70),QColor(132,60,41)));
    p.drawPath(crown);
    p.save();
    p.setClipPath(crown);
    for(int i=-4;i<=4;i++){
        double x=i*25.;
        plate(p,{x-5,-88,10,88},QColor(68,41,46,110));
        plate(p,{-99,x-5,198,10},QColor(72,43,44,101));
        plate(p,{x+6,-88,2,88},QColor(255,199,96,157));
        plate(p,{-99,x+6,198,2},QColor(255,204,100,166));
    }
    p.restore();
    for(int s:{-1,1}){
        p.save();
        p.scale(s,1);
        face(p,{{2,-77},{31,-96},{40,-85},{32,-75},{15,-72}},teal,ink,5);
        p.restore();
    }
    ellipse(p,{0,-77},12,8,gold,5);
    QPainterPath brim;
    brim.moveTo(-103,1);
    brim.cubicTo(-78,-28,88,-26,109,0);
    brim.cubicTo(138,43,43,-5,-83,19);
    brim.quadTo(-117,24,-103,1);
    line(p,ink,6);
    p.setBrush(blend(-14,20,QColor(177,95,53),QColor(106,57,50)));
    p.drawPath(brim);
    curve(p,{-87,1},{-6,-19},{91,-1},QColor(238,171,91),3);
    p.restore();
}

inline void head(QPainter &p,double t,QPointF look,double shock,double blush,double tilt,bool hat=true){
    p.save();
    p.rotate(tilt);
    for(int s:{-1,1}){
        double y=-74+5*std::sin(t*5+s)+16*blush;
        ellipse(p,{s*94.,y},38,39,fur,7);
        ellipse(p,{s*94.,y+3},24,26,QColor(194,91,78));
        ellipse(p,{s*94.,y+8},21,18,QColor(255,173,146));
    }
    QPainterPath faceShape;
    faceShape.moveTo(0,-98);
    faceShape.cubicTo(79,-98,110,-67,116,-7);
    faceShape.cubicTo(160,57,99,97,0,95);
    faceShape.cubicTo(-99,97,-160,57,-116,-7);
    faceShape.cubicTo(-110,-67,-79,-98,0,-98);
    line(p,ink,7);
    p.setBrush(blend(-73,69,QColor(255,179,74),QColor(209,112,47)));
    p.drawPath(faceShape);
    p.save();
    p.setClipPath(faceShape);
    QPainterPath cheeks;
    cheeks.moveTo(-132,30);
    cheeks.cubicTo(-111,-9,-65,14,-39,12);
    cheeks.cubicTo(-6,12,-20,-62,0,-66);
    cheeks.cubicTo(20,-62,6,12,39,12);
    cheeks.cubicTo(65,14,111,-9,132,30);
    cheeks.lineTo(134,104);
    cheeks.lineTo(-134,104);
    cheeks.closeSubpath();
    p.fillPath(cheeks,blend(16,92,QColor(255,246,210),QColor(255,214,153)));
    p.restore();
    double blink=0;
    for(double at:{3.73,5.64,8.92,13.43,17.53,20.28,21.11,24.13,26.25,27.04})
        blink=std::max(blink,arc(at,at+.173,t));
    for(int s:{-1,1}){
        p.save();
        p.scale(s,1);
        ellipse(p,{87,33},20+blush*9,10+blush*8,QColor(250,119,100,int(92+130*blush)));
        for(int j=0;j<3;j++){
            line(p,QColor(235,114,85,int(128*blush)),3);
            p.drawLine(74+j*10,38,79+j*10,27);
        }
        // Wide eyes follow the glass and then meet the viewer.
        p.save();
        p.translate(54,-4+look.y()*5);
        p.scale(1+.11*shock,std::max(.045,1-blink)*(1+.17*shock));
        ellipse(p,{0,0},25,30,QColor(255,252,232),4);
        QPointF focus(look.x()*s*7,look.y()*8);
        ellipse(p,focus,19-3*shock,24-3*shock,ink);
        ellipse(p,focus+QPointF(0,13),12,6,QColor(127,65,46));
        ellipse(p,focus+QPointF(-6*s,-10),7,8,Qt::white);
        ellipse(p,focus+QPointF(8*s,1),3,3,cream);
        p.restore();
        double by=-39-9*shock+blush*6;
        curve(p,{33,by+7-8*blush},{46,by-7},{65,by+blush*7},ink,6);
        for(int j=0;j<2;j++){
            double y=46+j*10.;
            curve(p,{94,y},{125,y-3},{145-j*4.,y-14+22*j+3*std::sin(t*7)},ink,3.5);
        }
        for(int j=0;j<3;j++)ellipse(p,{40.+j*8,44.+5*(j%2)},2.4,2.4,QColor(157,81,53));
        p.restore();
    }
    if(shock>.33){
        ellipse(p,{0,57},10+4*shock,9+9*shock,ink);
        ellipse(p,{0,64},7,4,rose);
    }else{
        plate(p,{-11,45,22,19},ink,5);
        for(double x:{-8.,1.})plate(p,{x,46,7,14},Qt::white,2);
    }
    for(int s:{-1,1})curve(p,{0,33},{s*8.,56},{s*25.,41},ink,4);
    ellipse(p,{0,26},14,9,QColor(216,103,84),4);
    ellipse(p,{-4,23},5,2.7,cream);
    if(hat)cap(p);
    p.restore();
}

inline void paw(QPainter &p,QPointF pt,double angle){
    p.save();
    p.translate(pt);
    p.rotate(angle);
    ellipse(p,{0,0},22,19,QColor(255,183,147),5);
    for(double x:{-7.,5.}){
        line(p,QColor(172,84,74),3);
        p.drawLine(QPointF(x,5),QPointF(x+2,14));
    }
    p.restore();
}

inline void foot(QPainter &p,QPointF pt,double sole,int side){
    p.save();
    p.translate(pt);
    p.rotate(side*(13*sole-9));
    ellipse(p,{0,0},30+sole*4,17+sole*18,cream,6);
    p.setOpacity(1-sole);
    for(int i:{-1,0,1})ellipse(p,{i*14.,7-sole*22},6,6,rose);
    if(sole>.01){
        p.setOpacity(sole);
        print(p,{0,0},1.43,0,QColor(213,99,89));
    }
    p.restore();
}

inline void coat(QPainter &p){
    ellipse(p,{0,106},92,71,fur,7);
    ellipse(p,{0,110},69,66,cream);
    for(int s:{-1,1}){
        p.save();
        p.scale(s,1);
        face(p,{{0,67},{70,37},{111,130},{79,153},{31,158}},
             blend(84,168,QColor(34,140,129),QColor(16,78,87)),ink,6);
        face(p,{{2,85},{81,61},{65,116}},QColor(56,164,146),ink,5);
        p.restore();
    }
    face(p,{{-17,79},{13,79},{23,114},{9,145},{-11,126}},QColor(203,65,48),ink,5);
    ellipse(p,{0,98},13,11,gold,5);
    ellipse(p,{-3,95},5,3,paper);
}

inline void sleeve(QPainter &p,int side,QPointF end){
    QPointF base(66*side,87),elbow(113*side,132);
    curve(p,base,elbow,end,ink,39);
    curve(p,base,elbow,end,teal,28);
    curve(p,base,elbow,end,QColor(48,141,127),11);
}
}
#endif
