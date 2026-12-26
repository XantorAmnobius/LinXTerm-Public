#ifndef LINXTERM_LAYER8_SCENE_H
#define LINXTERM_LAYER8_SCENE_H

#include "layer8_art.h"

// All floors, switch states and outages belong to this drawing.
class Layer8Scene {
public:
    static constexpr double duration(){return 37.;}
    static constexpr double stillTime(){return 29.37;}
    bool empty() const {return source.isNull();}
    double lastMove() const {return moved;}
    int online(double t) const {
        int count=0;
        for(int floor=1;floor<=7;floor++)if(t>=check(floor) && t<trip(floor))count++;
        return count;
    }

    void prepare(const QImage &picture){
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1320.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        bounds=QRectF(-w/2,405-h/2,w,h);
        moved=-10;
        inked=layer8_art::impression();
        output=QImage(source.size(),QImage::Format_RGB32);
        skyline=QImage(source.size(),QImage::Format_RGB32);
        QPainter p(&skyline);
        view(p);
        layer8_art::city(p,w,h);
    }

    void touch(double x,double y,double t){
        if(t<4.31 || t>13.76)return;
        pointer=bounds.topLeft()+QPointF(x*w,y*h);
        moved=t;
    }

    const QImage &frame(double t){
        using namespace layer8_art;
        if(empty() || t<=.16 || (t>=31.65 && t<=32.61) || t>=36.82)return source;
        output.fill(ink.rgb());
        QPainter p(&output);
        view(p);
        if(t>32.61){
            encore(p,t);
            return output;
        }
        const double close=ease(14.89,16.29,t)*(1-ease(20.95,22.14,t));
        const double crash=shake(t-19.96,19)+shake(t-27.48,13);
        p.save();
        p.translate(crash,crash*.73);
        if(close<1)building(p,t);
        if(close>0)penthouse(p,t,close);
        if(t>23.32)ruling(p,t);
        p.restore();

        // The window splits into eight sliding walls, one for each floor.
        const double shut=1-ease(.16,2.37,t)+ease(30.13,31.65,t);
        if(shut>0){
            for(int i=0;i<8;i++){
                double part=ease(.022*i,.84+.022*i,shut);
                double x=bounds.left()+(i%2?w:-w)*(1-part);
                double y=bounds.top()+h*i/8;
                QRectF from(0,source.height()*i/8.,source.width(),source.height()/8.);
                p.drawImage(QRectF(x,y,w,h/8+.4),source,from);
                if(part>0 && part<1)plate(p,{x+(i%2?0:w-6),y,6,h/8},gold);
            }
        }
        return output;
    }

private:
    QImage source,output,skyline,inked;
    QPointF pointer;
    QRectF bounds;
    double w=0,h=0,scale=1,moved=-10;

    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(-bounds.topLeft());
        p.setRenderHint(QPainter::Antialiasing);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
    }

    static double check(int floor){return 5.16+1.25*(floor-1);}
    static double trip(int floor){return 21.66+.31*(7-floor);}
    static double level(int floor){return 730-91*(floor-1);}
    static double shake(double age,double force){
        if(age<0 || age>1.3)return 0;
        return force*std::sin(48*age)*std::exp(-3.8*age);
    }

    static double carY(double t){
        using namespace layer8_art;
        double y=level(1);
        for(int i=2;i<=7;i++)y-=91*ease(check(i)-.96,check(i)-.24,t);
        // It nearly gives up between Application and the mysterious eighth floor.
        return y-28*arc(13.06,13.84,t)-91*ease(13.9,14.84,t)
               +4*arc(14.81,15.07,t)+6*arc(20.2,20.66,t);
    }

    static void floorPanel(QPainter &p,int n,double t,double car){
        using namespace layer8_art;
        static const char *const names[]={"Physical","Data Link","Network","Transport",
                                          "Session","Presentation","Application","User"};
        double y=level(n);
        bool off=n!=8 && t>=trip(n);
        bool pass=n!=8 && !off && t>=check(n);
        bool here=std::abs(y-car)<30;
        QColor tint=bands[n-1];
        p.save();
        p.translate(0,y);
        plate(p,{-320,-43,897,86},here?tint:steel,8);
        plate(p,{-316,-39,889,78},blend(-39,39,QColor(42,54,88),QColor(19,28,51)),6);
        plate(p,{-308,-30,53,60},tint,6);
        lettering(p,{-308,-31,53,62},QString::number(n),39,ink);
        lettering(p,{-249,-30,201,60},n==8 && t<16.09?"Restricted":names[n-1],28,here?white:tint);
        if(n!=8){
            p.save();
            p.translate(210,0);
            machine(p,n,std::min(t,trip(n)));
            p.restore();
            if(off)plate(p,{-315,-39,788,78},QColor(5,6,19,188),6);
        }else{
            stripes(p,{-22,-26,464,52});
            plate(p,{78,-34,265,68},ink,6);
            label(p,{79,-33,263,66},30,red,t<16.09?"?  ?  ?":"OVERRIDE");
        }
        QColor state=off || (n==8 && t>=19.96)?red:pass?mint:here?gold:steel;
        light(p,{523,0},22,state);
        line(p,ink,6);
        if(pass){
            p.drawLine(511,0,521,9);
            p.drawLine(521,9,535,-10);
        }else if(off || (n==8 && t>=19.96)){
            p.drawLine(514,-9,532,9);
            p.drawLine(514,9,532,-9);
        }else p.drawLine(513,0,533,0);
        if(off)sparks(p,{493,5},t-trip(n),11);
        p.restore();
    }

    void building(QPainter &p,double t) const {
        using namespace layer8_art;
        double approach=ease(1.57,2.95,t)*(1-ease(4.11,5.49,t));
        double zoom=1+2.16*approach+.083*ease(4.27,5.4,t)*(1-ease(13.1,14.1,t));
        double y=carY(t);
        QPointF center(-459*approach,405+309*approach+(y-405)*(zoom-1)*.39*(1-approach));
        p.save();
        p.translate(0,405);
        p.scale(zoom,zoom);
        p.translate(-center);
        p.drawImage(bounds,skyline);
        for(int n=1;n<=8;n++)floorPanel(p,n,t,y);
        double drop=std::fmod(y,29.);
        for(int i=-1;i<=25;i++){
            double top=56+i*29+drop;
            if(top<53 || top>754)continue;
            plate(p,{-578,top,9,14},steel,2);
            plate(p,{-357,top,9,14},steel,2);
        }
        // Outside landing at the base of the shaft.
        plate(p,{-973,764,418,29},ink,4);
        stripes(p,{-973,766,418,12});
        p.save();
        p.translate(-463,y);
        plate(p,{-102,-46,204,92},ink,8);
        plate(p,{-97,-41,194,82},blend(-41,41,QColor(63,158,182),QColor(17,41,72)),5);
        plate(p,{-89,-36,178,72},QColor(24,32,58),4);
        if(t<23.32){
            double walk=ease(2.64,4.11,t);
            p.save();
            p.translate(-328*(1-walk)+7,34);
            p.scale(.402,.402);
            engineer(p,t,1,arc(2.63,4.17,t),t>19.96,true,0);
            p.restore();
        }
        // The sliding glass door leaves the engineer in view.
        const double door=ease(4.03,4.46,t);
        p.save();
        p.setClipRect(QRectF(-94,-39,188,78));
        for(int s:{-1,1}){
            double left=s*47*door-47+94*s*(1-door);
            plate(p,{left,-39,94,78},QColor(127,229,244,33));
            face(p,{{left,-39},{left+19,-39},{left+66,39},{left+46,39}},QColor(197,239,255,35));
            plate(p,{left+(s<0?0:90),-39,4,78},blue);
        }
        p.restore();
        for(double dy:{-43.,38.})plate(p,{-95,dy,190,5},t<19.96?blue:red,2);
        p.restore();
        if(t>4.25 && t<14.83){
            QPointF bulb(-456,y-21);
            QPointF aim(70+191*std::sin(t*5),y);
            double hold=1-ease(moved+.53,moved+1.18,t);
            aim+=((pointer-QPointF(0,405))/zoom+center-aim)*hold;
            QPointF v=aim-bulb;
            double dist=std::max(1.,std::hypot(v.x(),v.y()));
            QPointF normal(-v.y()*63/dist,v.x()*63/dist);
            p.setOpacity(ease(4.25,4.49,t)*(1-ease(13.74,14.83,t)));
            face(p,{bulb,aim+normal,aim-normal},QColor(255,233,119,40));
            halo(p,aim,91,QColor(255,233,141,175));
            halo(p,bulb,33,QColor(255,249,184,164));
        }
        p.restore();
    }

    void penthouse(QPainter &p,double t,double open) const;
    void ruling(QPainter &p,double t) const;
    void encore(QPainter &p,double t) const;
};

// Open the top storey into a full-height cutaway for the forbidden switch.
inline void Layer8Scene::penthouse(QPainter &p,double t,double open) const {
    using namespace layer8_art;
    p.save();
    // Reveal the occupied floor behind opaque doors before sliding them open.
    p.translate(0,54*(1-open));
    p.scale(1,.12+.88*open);
    p.setOpacity(open);
    bool alert=t>=19.96;
    QColor led=alert?red:blue;
    plate(p,bounds.adjusted(-35,-35,35,35),ink);
    p.setOpacity(1);
    plate(p,{-637,38,1274,730},blend(32,769,QColor(83,100,144),QColor(38,42,70)),19);
    for(double x:{-594.,-274.,488.,593.}){
        plate(p,{x-16,46,32,687},ink,9);
        for(int j=0;j<19;j++)plate(p,{x-9,61.+j*35,18,18},steel,4);
    }
    plate(p,{-567,111,1028,593},ink,11);
    plate(p,{-551,127,978,558},blend(124,690,QColor(33,42,79),QColor(58,81,122)),5);
    plate(p,{-554,684,1137,56},ink,5);
    stripes(p,{-547,696,1124,27});
    for(int j=0;j<4;j++)plate(p,{-547,146.+126*j,961,10},ink,3);
    for(double x:{-501.,-337.}){
        plate(p,{x,135,16,529},steel,5);
        plate(p,{x+4,137,3,522},blue,1);
    }
    plate(p,{-548,206,289,445},ink,12);
    plate(p,{-539,219,270,421},blend(221,646,QColor(60,112,158),QColor(20,41,70)),8);
    plate(p,{-531,225,254,405},QColor(22,38,71),7);
    plate(p,{-531,231,254,14},led,7);
    plate(p,{-530,611,253,16},led,6);
    plate(p,{-468,141,127,56},ink,11);
    label(p,{-468,141,127,56},42,led,"08");
    p.save();
    p.translate(-401,610);
    p.scale(1.49,1.49);
    engineer(p,t,1,0,alert,true,-6*arc(17.27,18.82,t)+7*arc(19.3,19.95,t));
    p.restore();
    face(p,{{-528,259},{-497,259},{-326,610},{-359,610}},QColor(170,250,255,37));

    plate(p,{-254,111,730,555},ink,16);
    plate(p,{-244,123,710,531},blend(119,647,alert?QColor(80,26,50):QColor(37,41,82),QColor(109,57,82)),10);
    halo(p,{102,377},380,alert?QColor(255,50,18,111):QColor(251,157,86,86));
    for(int j=0;j<3;j++)plate(p,{-224,190.+j*119,665,9},QColor(21,17,41,127),3);
    p.save();
    p.setClipRect(QRectF(-244,123,710,531));
    double reveal=ease(16.09,17.24,t);
    if(reveal>0)operatorDesk(p,t);
    for(int s:{-1,1}){
        double x=111+355*reveal*s+(s<0?-357:0);
        plate(p,{x,123,357,537},blend(129,667,QColor(105,127,158),QColor(47,56,89)));
        plate(p,{x+31,141,291,489},steel,16);
        stripes(p,{x,362,359,47});
        plate(p,{x+(s<0?340:0),123,17,540},ink);
    }
    p.restore();
    plate(p,{-247,51,717,96},ink,15);
    lettering(p,{-226,58,675,78},alert?"SYSTEM OFFLINE":"LAYER 8   /   USER",57,alert?red:white);
    // The lamps in this column repeat the status of the seven lower floors.
    for(int i=1;i<=7;i++){
        double y=605-(i-1)*77;
        plate(p,{511,y-31,65,62},ink,9);
        QColor c=t>=trip(i)?red:mint;
        label(p,{511,y-32,65,53},28,c,QString::number(i));
        plate(p,{521,y+16,45,7},c,3);
    }
    p.restore();
}

inline void Layer8Scene::ruling(QPainter &p,double t) const {
    using namespace layer8_art;
    double enter=ease(23.32,25.06,t);
    double impact=arc(27.28,27.88,t);
    double turn=ease(24.95,25.69,t);
    plate(p,bounds,QColor(18,11,37,int(163*enter)));
    if(t>=25.55){
        p.save();
        p.translate(164,421-891*(1-ease(25.55,26.55,t)));
        p.rotate(-6);
        plate(p,{-371,-154,766,345},QColor(3,10,31,153),17);
        plate(p,{-382,-175,764,348},ink,15);
        plate(p,{-374,-167,748,332},blend(-170,169,white,QColor(251,212,152)),11);
        for(double y:{-145.,145.})plate(p,{-357,y,714,3},QColor(176,134,91));
        if(t>=27.48)p.drawImage(QRectF(-344,-109,688,219),inked);
        p.restore();
    }
    // Step out of the lift and turn, with the toolbox at his feet. He takes the
    // stamp to the paper, and leaves it again so that it can be read.
    const double side=-456+58*enter;
    double there=ease(26.42,27.36,t)*(1-ease(27.72,28.66,t));
    double steps=arc(26.42,27.36,t)+arc(27.72,28.66,t);
    double x=side+21*impact+232*there;
    double y=127+500*enter-24*std::abs(std::sin(t*13))*arc(23.32,25.06,t);
    double size=.402+1.65*enter;
    p.save();
    p.translate(x,y);
    p.scale(size*(.83+.17*turn+.09*(1-enter)),size*(1-.12*impact));
    engineer(p,t,turn>.69 && steps<.1?0:1,arc(23.32,25.06,t)+steps,t<24.56,false,8*arc(24.96,25.92,t)-6*impact);
    p.restore();
    p.save();
    p.translate(side-135*enter,y-10);
    p.scale(size*.82,size*.82);
    toolbox(p);
    p.restore();
    if(t<25.55)return;
    // The hand stays on the handle throughout the wind-up, hit and rebound.
    double arm=ease(25.55,26.41,t);
    double hit=ease(26.96,27.48,t);
    double pull=ease(27.64,28.66,t);
    double stampScale=.28*arm+.72*hit-.676*pull+.069*arc(27.42,27.64,t);
    QPointF rest(x+151,y-97);
    QPointF pos(-143+307*hit-329*pull,550-154*arc(26.29,27.48,t)-129*hit
                -152*arc(27.6,28.68,t)+236*pull);
    pos=rest+(pos-rest)*arm;
    double angle=21*(1-hit)-6*hit-17*pull;
    QTransform pose;
    pose.translate(pos.x(),pos.y());
    pose.rotate(angle);
    pose.scale(stampScale,stampScale);
    QPointF grip=pose.map(QPointF(-53,-121));
    QPointF elbow=(grip+rest)*.5+QPointF(0,87-58*impact);
    curve(p,rest,elbow,grip,ink,51);
    curve(p,rest,elbow,grip,QColor(120,201,45),31);
    p.save();
    p.setTransform(pose,true);
    stamp(p);
    p.restore();
    p.save();
    p.translate(grip);
    p.scale(2.14+stampScale,2.14+stampScale);
    glove(p,{0,0},angle);
    p.restore();
    if(t>27.48 && t<28.2){
        p.save();
        double u=(t-27.48)/.72;
        p.setOpacity(1-u);
        for(int j=0;j<30;j++){
            double a=6.2831853*seed(j);
            QPointF v(std::cos(a),std::sin(a));
            QPointF at(164+v.x()*(373+128*u),421+v.y()*(168+125*u)+57*u*u);
            line(p,j%2?gold:red,7-5*u);
            p.drawLine(at,at+v*27);
        }
        p.restore();
    }
}

inline void Layer8Scene::encore(QPainter &p,double t) const {
    using namespace layer8_art;
    double jolt=shake(t-34.61,14);
    p.drawImage(bounds.translated(jolt,jolt*.61),source);
    double show=ease(32.61,33.17,t)*(1-ease(36.04,36.82,t));
    double reach=ease(33.86,34.36,t)*(1-ease(34.95,35.29,t));
    double there=ease(32.84,33.94,t)*(1-ease(35.2,36.3,t));
    double tap=ease(34.43,34.63,t)*(1-ease(34.87,35.19,t));
    QPointF center(bounds.right()-312,bounds.bottom()+133-show*299);
    p.save();
    p.translate(center);
    p.rotate(4*arc(32.99,33.47,t));
    p.scale(.85,.85);
    button(p,tap);
    p.restore();
    if(there>0){
        // The user comes in from the side for one more press, and goes again.
        const double size=.86;
        p.save();
        p.translate(bounds.right()+190,bounds.bottom()-256);
        p.scale(size,size);
        QPointF at=hops(there,{(center.x()+194-bounds.right()-190)/size,0},4);
        user(p,t,at,{-.87,.4},.24+tap*.5,-8+6*tap);
        QPointF tip((center.x()+28-bounds.right()-190)/size,(133-299-128+44*tap+256)/size);
        QPointF paw=at+QPointF(-115,104);
        arm(p,at+QPointF(-80,87),paw+(tip-paw)*reach);
        p.restore();
    }
    sparks(p,center+QPointF(-77,-33),t-34.61,15);
}
#endif
