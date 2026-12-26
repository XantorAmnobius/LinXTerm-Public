#ifndef LINXTERM_PICNIC_ART_H
#define LINXTERM_PICNIC_ART_H

#include "pebkac_art.h"

namespace picnic_art {
using namespace pebkac_art;
inline const QColor strawberry(229,51,64),crust(178,78,34),leaf(35,118,72);

inline void cloud(QPainter &p,QPointF at,double size){
    p.save();
    p.translate(at);
    p.scale(size,size);
    for(int layer:{0,1}){
        QColor c=layer?QColor(255,253,225):QColor(194,235,227);
        p.translate(0,-9*layer);
        plate(p,{-104,-33,208,45},c,22);
        ellipse(p,{-48,-30},36,34,c);
        ellipse(p,{0,-41},46,47,c);
        ellipse(p,{47,-29},29,30,c);
    }
    p.restore();
}

inline void flower(QPainter &p,QPointF pt,double size,int i){
    p.save();
    p.translate(pt);
    p.scale(size,size);
    curve(p,{0,0},{-11,19},{-4,34},leaf,4);
    ellipse(p,{-13,22},11,5,QColor(69,149,55));
    ellipse(p,{4,27},10,4,QColor(35,120,56));
    QColor petals=i%3?QColor(255,251,217):QColor(255,111,75);
    for(int k=0;k<7;k++){
        p.rotate(360./7);
        ellipse(p,{0,-10},5,9,petals);
    }
    ellipse(p,{0,0},7,7,gold);
    ellipse(p,{-2,-2},3,3,QColor(255,236,121));
    p.restore();
}

// Paint the distant landscape only once. The nearer clouds drift independently.
inline void meadow(QPainter &p,double w,double h){
    const double l=-w/2,r=w/2,top=405-h/2,bottom=405+h/2;
    plate(p,{l,top,w,h},blend(top,382,QColor(54,175,221),QColor(208,247,224)));
    halo(p,{387,111},220,QColor(255,250,174,204));
    ellipse(p,{387,111},66,66,QColor(255,234,133));
    ellipse(p,{387,108},59,59,QColor(255,247,184));
    for(int i=0;i<3;i++){
        QPainterPath hills;
        hills.moveTo(l,bottom);
        for(double x=l;x<=r+14;x+=14){
            double y=296+i*65+38*std::sin(x/166.+i*1.95)+13*std::cos(x/71.+i);
            hills.lineTo(x,y);
        }
        hills.lineTo(r,bottom);
        QColor colors[]={QColor(96,190,155),QColor(109,191,97),QColor(181,218,90)};
        p.fillPath(hills,blend(241,530,colors[i],i==2?QColor(102,184,72):QColor(65,164,120)));
    }
    for(int j=0;j<55;j++){
        double x=l+seed(j)*w,y=312+seed(201+j)*72;
        double s=8+seed(j+47)*16;
        ellipse(p,{x,y},s,s*1.3,j%2?QColor(76,169,94):QColor(53,146,109));
    }
    plate(p,{l,385,w,bottom-385},blend(385,765,QColor(184,218,88),QColor(45,153,79)));
    // White fence around the pasture.
    for(int j:{0,1})plate(p,{l,358.+23*j,w,9},QColor(235,234,167),3);
    for(double x=l+21;x<r;x+=88){
        face(p,{{x-8,407},{x-8,346},{x,337},{x+8,346},{x+8,407}},QColor(255,243,194));
        plate(p,{x+4,346,5,61},QColor(198,196,144));
    }
    for(int sign:{-1,1}){
        p.save();
        p.translate(sign*std::max(565.,r*.8),0);
        p.scale(sign,1);
        ellipse(p,{21,431},136,19,QColor(34,111,73,96));
        face(p,{{-32,432},{-9,358},{-29,279},{-96,226},{-79,220},{-13,254},
                {-4,177},{14,171},{15,277},{73,237},{83,249},{19,306},{24,393},{42,432}},
             blend(232,430,QColor(118,72,54),QColor(134,86,52)));
        for(int i=0;i<23;i++){
            double x=-131+261*seed(i+60),y=130+123*seed(i+43);
            double radius=53+37*seed(i+341);
            ellipse(p,{x,y},radius,radius,blend(y-radius,y+radius,
                i%3?QColor(137,200,70):QColor(82,185,90),QColor(21,127,78)));
            for(int k=0;k<3;k++)ellipse(p,{x-22+k*19.,y-36+11*seed(k+i)},10,5,QColor(205,231,93,105));
        }
        for(int j=0;j<11;j++){
            double x=-141+289*seed(527+j),y=156+102*seed(632+j);
            ellipse(p,{x,y},9,10,QColor(238,74,53));
            ellipse(p,{x-2,y-3},3,3,QColor(255,189,106));
            ellipse(p,{x+3,y-10},6,3,leaf);
        }
        p.restore();
    }
    for(int i=0;i<340;i++){
        double x=l+seed(i+37)*w,y=396+seed(i+409)*(bottom-396);
        double size=.26+seed(i+217)*.55;
        if(i%3){
            for(int s:{-1,1}){
                line(p,i%4?QColor(45,142,68,130):QColor(229,245,121,134),2+size);
                p.drawLine(QPointF(x,y),QPointF(x+size*s*9,y-size*14));
            }
        }else flower(p,{x,y},size,i/3);
    }
    for(int i=0;i<56;i++)flower(p,{l+w*seed(88+i),399+seed(123+i)*83},.29+seed(61+i)*.55,i);
}

// The reverse of the window is a red gingham blanket in perspective.
inline void gingham(QPainter &p,double wide,double bottom){
    QPainterPath cloth;
    cloth.moveTo(-475,437);
    cloth.lineTo(475,437);
    cloth.lineTo(wide,bottom);
    cloth.lineTo(-wide,bottom);
    cloth.closeSubpath();
    p.save();
    p.setClipPath(cloth);
    p.fillPath(cloth,blend(437,bottom,QColor(255,245,211),QColor(255,228,185)));
    const QColor check(216,39,64,135);
    for(int i=-8;i<8;i+=2){
        face(p,{{475.*i/8,437},{475.*(i+1)/8,437},{wide*(i+1)/8,bottom},{wide*i/8,bottom}},check);
    }
    for(double y=437;y<bottom;){
        double dy=30+(y-437)*.079;
        plate(p,{-wide,y,2*wide,dy},check);
        y+=2*dy;
    }
    for(double y=437;y<bottom;y+=5)plate(p,{-wide,y,2*wide,1},QColor(255,251,204,35));
    for(int s:{-1,1}){
        line(p,paper,9);
        p.drawLine(QPointF(s*467.,437),QPointF(s*(wide-9),bottom));
    }
    plate(p,{-478,439,956,5},paper);
    p.restore();
    line(p,QColor(145,51,52),3);
    p.drawPath(cloth);
}

inline void shades(QPainter &p,double shine){
    line(p,ink,10);
    p.drawLine(-112,-29,112,-29);
    for(int s:{-1,1}){
        p.save();
        p.scale(s,1);
        QPainterPath rim;
        rim.moveTo(8,-27);
        rim.quadTo(24,-42,103,-30);
        rim.cubicTo(109,50,20,55,10,-4);
        rim.closeSubpath();
        line(p,ink,8);
        p.setBrush(blend(-37,32,QColor(58,54,107),QColor(10,27,45)));
        p.drawPath(rim);
        p.setClipPath(rim);
        face(p,{{0,4},{55,-6},{126,5},{119,40},{0,40}},QColor(23,126,136,164));
        for(double x:{26.,42.}){
            line(p,QColor(163,240,245,146),x==26?9:4);
            p.drawLine(QPointF(x+29,-43),QPointF(x-15,30));
        }
        if(shine>0){
            line(p,QColor(255,254,224,195),15);
            p.drawLine(QPointF(shine*185-25,-42),QPointF(shine*185-75,39));
        }
        p.restore();
    }
}

inline void sandwich(QPainter &p,int bites){
    p.save();
    // Remove a new scallop at each bite, through the entire sandwich.
    QPainterPath slice;
    slice.addRect(-120,-88,240,176);
    for(int i=0;i<bites;i++){
        QPainterPath teeth;
        for(int j=-1;j<=1;j++){
            QPainterPath circle;
            circle.addEllipse(QPointF(14*j+((i%2)?-17:13),-49+i*6.+std::abs(j)*4),14,14);
            teeth=teeth.united(circle);
        }
        slice=slice.subtracted(teeth);
    }
    p.setClipPath(slice,Qt::IntersectClip);
    plate(p,{-82,17,164,35},ink,14);
    plate(p,{-77,16,154,30},crust,11);
    plate(p,{-73,16,146,23},QColor(255,197,100),9);
    plate(p,{-83,-3,166,32},ink,14);
    for(int i=0;i<7;i++)ellipse(p,{-72.+24*i,14+6*std::sin(5*i)},15,12,QColor(109,186,45),4);
    plate(p,{-79,-6,158,22},ink,9);
    plate(p,{-75,-4,150,15},strawberry,6);
    face(p,{{-85,-11},{-52,12},{1,-2},{41,14},{85,-12}},QColor(255,211,43),ink,4);
    plate(p,{-85,-46,170,41},ink,20);
    plate(p,{-80,-41,160,31},crust,17);
    plate(p,{-77,-41,154,24},QColor(255,219,133),11);
    for(int i=0;i<10;i++)ellipse(p,{-63.+i*14,-32.+4*std::sin(i*3)},3,2,paper);
    if(bites>0){
        p.setClipRect(QRectF(-62,-46,125,76),Qt::IntersectClip);
        line(p,ink,8);
        p.drawPath(slice);
    }
    p.restore();
}

inline void berry(QPainter &p){
    QPainterPath fruit;
    fruit.moveTo(0,48);
    fruit.cubicTo(-31,43,-81,-53,0,-42);
    fruit.cubicTo(81,-53,31,43,0,48);
    line(p,ink,5);
    p.setBrush(blend(-49,48,QColor(255,85,73),QColor(197,23,61)));
    p.drawPath(fruit);
    for(int i=0;i<4;i++)for(int j=-3+i;j<=3-i;j+=2)
        ellipse(p,{j*9.,i*15.-17},2.8,4.4,gold);
    face(p,{{-39,-46},{-12,-47},{-7,-66},{13,-47},{36,-50},
            {18,-30},{8,-38},{0,-24},{-11,-36},{-22,-30}},QColor(112,186,52),ink,4);
}

inline void lemonade(QPainter &p){
    face(p,{{-40,-48},{40,-48},{29,54},{-29,54}},QColor(225,251,233),ink,5);
    face(p,{{-32,-19},{32,-19},{24,48},{-24,48}},blend(-22,56,QColor(255,211,35),QColor(255,148,53)));
    for(double y:{-10.,11.,29.})plate(p,{-15+7*std::sin(y),y,20,16},QColor(255,255,208,166),4);
    line(p,strawberry,7);
    p.drawLine(4,22,24,-79);
    p.drawLine(24,-79,47,-86);
    plate(p,{-45,-53,90,10},ink,4);
    ellipse(p,{-32,-54},25,25,gold,4);
    for(int i=0;i<8;i++){
        line(p,paper,3);
        p.drawLine(QPointF(-32,-54),QPointF(-32+22*std::sin(i*.7854),-54+22*std::cos(i*.7854)));
    }
}

// Eight poses of a six-legged walk cycle shared by the whole colony.
inline QImage ant(int phase,bool carrying){
    QImage tile(104,88,QImage::Format_ARGB32_Premultiplied);
    tile.fill(Qt::transparent);
    QPainter p(&tile);
    p.setRenderHint(QPainter::Antialiasing);
    p.translate(52,54);
    double angle=phase*.785398;
    for(int side:{-1,1})for(int leg=-1;leg<=1;leg++){
        double step=side*(leg==0?-1:1);
        QPointF knee(leg*17.+5*step*std::sin(angle),3);
        QPointF toe(leg*22.+8*step*std::sin(angle),22-9*std::max(0.,step*std::cos(angle)));
        line(p,side>0?ink:QColor(88,44,45),5);
        p.drawLine(QPointF(leg*5.,-3),knee);
        p.drawLine(knee,toe);
        p.drawLine(toe,toe+QPointF(5,0));
    }
    if(carrying){
        for(int s:{-1,1}){
            curve(p,{0,-2},{s*19.,-20},{s*12.,-44},ink,5);
            ellipse(p,{s*12.,-44},7,4,ink);
        }
    }
    ellipse(p,{-25,-8},19,14,QColor(65,39,54),4);
    ellipse(p,{-30,-15},7,3,QColor(161,102,98));
    ellipse(p,{0,-4},11,10,QColor(125,63,59),4);
    for(int s:{-1,1}){
        double x=24+s*15.+4*std::sin(angle);
        curve(p,{22,-19},{x,-43},{x+5,-39},ink,3);
        ellipse(p,{x+5,-39},3,3,ink);
    }
    ellipse(p,{23,-11},18,17,QColor(85,44,50),4);
    ellipse(p,{30,-13},7,9,cream);
    ellipse(p,{33,-13},3,5,ink);
    if(carrying){
        line(p,ink,3);
        p.drawLine(22,-24,38,-19);
    }
    return tile;
}

inline void flag(QPainter &p,double t){
    line(p,ink,5);
    p.drawLine(0,0,0,-88);
    ellipse(p,{0,-91},6,6,gold,3);
    face(p,{{0,-84},{-63,-64+6*std::sin(t*10)},{0,-44}},strawberry,ink,4);
    ellipse(p,{-21,-65},8,8,paper);
}

inline void notice(QPainter &p,double t,double h){
    double show=ease(22.11,23.33,t)*(1-ease(29.93,30.61,t));
    if(show<=0)return;
    p.save();
    p.translate(-363,244-478*(1-show));
    p.rotate(-4+6*arc(23.17,23.81,t)+std::sin(t*3)*.65);
    p.setOpacity(show);
    for(double x:{-162.,162.}){
        line(p,ink,7);
        p.drawLine(QPointF(x,-h),QPointF(x,-129));
    }
    plate(p,{-242,-137,493,295},QColor(29,34,45,58),27);
    plate(p,{-248,-149,496,298},ink,27);
    plate(p,{-240,-141,480,282},blend(-146,141,cream,QColor(255,223,153)),22);
    for(double x:{-162.,162.})ellipse(p,{x,-122},9,9,QColor(163,104,78),4);
    lettering(p,{-179,-123,358,82},"PICNIC",68,QColor(187,48,51));
    lettering(p,{-218,-52,436,42},"Problem In Chair, Not In Computer",24,ink,false);
    plate(p,{-218,2,436,65},teal,11);
    bug_art::label(p,{-207,4,414,61},25,cream,"PROBLEM REMOVED SUCCESSFULLY");
    lettering(p,{-221,73,442,51},"The computer would like that on record.",22,ink,false);
    p.restore();
}
}
#endif
