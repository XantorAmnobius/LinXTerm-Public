#ifndef LINXTERM_DNS_SCENE_H
#define LINXTERM_DNS_SCENE_H

#include "dns_art.h"
#include <QVariantMap>
#include <array>

// All the connections are drawn paths. The only inputs are the captured
// LinXTerm picture, four normalized layout coordinates and pointer motion.
class DnsScene {
public:
    static constexpr double duration() { return 27.; }
    static constexpr double stillTime() { return 22.25; }
    bool empty() const { return source.isNull(); }
    double lastMove() const { return moved; }

    void prepare(const QImage &picture,const QVariantMap &layout) {
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1200.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        moved=-10;
        waves.fill(Wave{});
        top=std::clamp(layout.value("top").toDouble(),.04,.24);
        tabs=std::clamp(layout.value("tabs").toDouble(),top,.35);
        side=std::clamp(layout.value("side").toDouble(),.035,.63);
        bottom=std::clamp(layout.value("bottom").toDouble(),.74,.96);
        output=QImage(source.size(),QImage::Format_RGB32);
        cabinet=QImage(source.size(),QImage::Format_RGB32);
        QPainter p(&cabinet);
        view(p);
        dns_art::rack(p,w,h);
    }

    void touch(double x,double y,double t) {
        if(t<.22 || t>23.7)return;
        moved=t;
        // Let earlier ripples travel even when the mouse keeps moving.
        if(t-waves.back().at<.16)return;
        std::rotate(waves.begin(),waves.begin()+1,waves.end());
        waves.back()={position(x,y),t};
    }

    const QImage &frame(double t) {
        using namespace dns_art;
        if(empty() || t<=.18 || t>=26.93)return source;
        QPainter p(&output);
        double open=ease(3.08,5.32,t)*(1-ease(23.69,24.96,t));
        p.drawImage(0,0,open==0 ? source : cabinet);
        view(p);
        if(open>0)lights(p,w,t);
        if(open<1)shutters(p,t,open);
        if(t<24.9){
            const auto pose=motion(t);
            for(int i=0;i<8;i++)lead(p,i,t,pose);
            if(t>5.13 && t<24.5)showTech(p,pose,t);
            if(t>5.15)display(p,t);
        }
        if(t>=24.49)later(p,t);
        return output;
    }

private:
    struct Pose {
        QTransform transform;
        QPointF left,right;
        double shrug=0;
    };

    QImage source,cabinet,output;
    struct Wave { QPointF center; double at=-10; };
    std::array<Wave,10> waves;
    double w=0,h=0,scale=1,top=0,tabs=0,side=0,bottom=0,moved=-10;

    QPointF position(double x,double y) const {return {(x-.5)*w,405+(y-.5)*h};}
    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(w/2,(h-810)/2);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        p.setRenderHint(QPainter::Antialiasing);
    }

    // Alternating panels of the real interface slide clear of the rack.
    void shutters(QPainter &p,double t,double open) const {
        using namespace dns_art;
        if(open>0){
            for(int i=0;i<8;i++){
                double u=ease(.016*(i%4),.94+.017*(i%4),open);
                double x=-w/2+(i%2?-w:w)*u;
                double y=405-h/2+i*h/8;
                QRectF from(0,i*source.height()/8.,source.width(),source.height()/8.);
                p.drawImage(QRectF(x,y,w,h/8+.5),source,from);
                if(u>0 && u<1)plate(p,{x+(i%2?w-6:0),y,6,h/8},mint);
            }
        }
        p.fillRect(QRectF(-w/2,405-h/2,w,h),
                   QColor(3,9,29,int(100*ease(.18,1.36,t)*(1-open)*(1-ease(23.75,24.9,t)))));
    }

    // Distance from the pointer sets the phase of an outward travelling wave.
    // Fixed ends stay in their ports.
    QPointF ripple(QPointF at,double u,double t) const {
        if(t-moved>1.6)return at;
        QPointF delta;
        for(const auto &wave:waves){
            double age=t-wave.at;
            if(age<0 || age>1.6)continue;
            double distance=std::hypot(at.x()-wave.center.x(),at.y()-wave.center.y());
            double phase=age-distance/815.;
            if(phase<0)continue;
            double gain=40*4*u*(1-u)*std::exp(-3.1*phase-distance/732.)
                        *(1-bug_art::ease(1.12,1.6,age));
            delta+=QPointF(gain*.6*std::sin(22*phase),gain*std::sin(29*phase));
        }
        return at+delta;
    }

    // Packets take the same sampled curve as the cord. During the failure
    // they hesitate and head back the way they came.
    static void packet(QPainter &p,const QPolygonF &points,double u,bool lost) {
        using namespace dns_art;
        double index=u*(points.size()-1);
        int i=std::clamp(int(index),0,int(points.size())-2);
        QPointF dir=points[i+1]-points[i];
        QPointF at=points[i]+dir*(index-i);
        halo(p,at,32,lost?QColor(255,56,87,205):QColor(116,255,242,198));
        p.save();
        p.translate(at);
        p.rotate(std::atan2(dir.y(),dir.x())*57.2958);
        plate(p,{-13,-7,26,14},lost?QColor(243,55,83):QColor(47,213,236),5);
        plate(p,{-10,-4,20,8},cream,3);
        p.restore();
    }

    void lead(QPainter &p,int i,double t,const Pose &pose) const {
        using namespace dns_art;
        const double start=.25+i*.31;
        const double fraction=ease(start,start+1.29,t)*(1-ease(23.64+i*.048,24.54+i*.04,t));
        if(fraction<=.001)return;
        const double dock=ease(3.08,5.32,t);
        const double sign=i%2?1:-1;
        const int row=i/2;
        const double edge=row%2?-1:1;
        QPointF a,b;
        if(row==0)a=position(sign<0?.15:.73,top);
        if(row==1)a=position(side,sign<0?.34:.71);
        if(row==2)a=position(sign<0?.44:.86,tabs);
        if(row==3)a=position(sign<0?.28:.68,bottom);
        b=position(sign<0?.85:.08,.22+.19*row+.03*sign);
        const QPointF port(sign*474,152+138*row);
        const QPointF end(sign*(319-58*(row/2)),edge>0?56:738);
        a+=(port-a)*dock;
        b+=(end-b)*dock;

        // Two bad guesses, one on either side. The plug follows the glove
        // until the bundle springs free and the leads return to the rack.
        double pull=0;
        if(i==4 || i==5){
            const double at=i==4?8.22:10.04;
            pull=ease(at,at+.42,t)*(1-ease(17.75,18.68,t));
            QPointF hand=pose.transform.map(i==4?pose.left:pose.right);
            QPointF trapped=pose.transform.map(QPointF(sign*123,61));
            const double wrap=ease(at+1.16,at+2.09,t);
            a+=(hand+(trapped-hand)*wrap-a)*pull;
        }
        const double chaos=ease(7.71,13.87,t)*(1-ease(17.72,19.16,t));
        const double tension=pulse(16.21,17.89,t);
        double sway=std::sin(t*(2.2+.18*i)+i*2)*(9+23*chaos);
        const double kick=t>17.77?std::sin((t-17.77)*18)*std::exp(-(t-17.77)*2.5)*149:0;
        QPointF c1=a+QPointF(sign*(-271-200*chaos+kick),edge*(209+sway));
        QPointF c2=b+QPointF(sign*(118-233*chaos+kick),edge*(327+74*row+sway));
        if(dock<1){
            c1+=(QPointF(a.x(),430+sign*237)-c1)*(1-dock);
            c2+=(QPointF(b.x()+sign*231,210+row*119)-c2)*(1-dock);
        }
        c1+=QPointF(-sign*tension*81,chaos*80);
        QPolygonF points;
        const int count=std::max(2,int(88*fraction));
        points.reserve(count+1);
        for(int j=0;j<=count;j++){
            double u=fraction*j/count,v=1-u;
            QPointF pt=a*(v*v*v)+c1*(3*v*v*u)+c2*(3*v*u*u)+b*(u*u*u);
            points.append(ripple(pt,u,t));
        }
        jack(p,port,.95*dock);
        if(dock<1)jack(p,a,ease(start,start+.22,t));
        QPainterPath path;
        path.addPolygon(points);
        cable(p,path,colors[i],17+2*(i%3));
        const QPointF tip=points.last(),v=tip-points[count-1];
        plug(p,tip,fraction>.994?(edge>0?0:180):90+std::atan2(v.y(),v.x())*57.2958,
             colors[i],.71);
        plug(p,a,sign*90*(1-pull)+pull*sign*39,colors[i],.78);
        if(fraction>.94){
            double cycle=t*(.41+.027*i)+.29*i;
            bool lost=t>7.72 && t<17.79 && i%3;
            double u=lost?.5+.45*std::sin(cycle*5.):std::fmod(cycle,1.);
            packet(p,points,u,lost);
        }
    }

    Pose motion(double t) const {
        using namespace dns_art;
        double enter=ease(5.13,6.79,t),exit=ease(23.45,24.49,t);
        double home=ease(10.13,11.62,t),cross=ease(8.63,9.84,t);
        double pull=pulse(16.22,17.78,t);
        double free=ease(17.76,19.32,t);
        double struggle=ease(10.66,13.4,t)*(1-ease(17.76,18.48,t));
        double kick=pulse(17.74,18.99,t);
        double shrug=ease(20.09,20.76,t)-.29*pulse(21.06,21.74,t)-ease(23.18,23.76,t);
        double x=-231+462*cross-231*home-38*free+20*struggle*std::sin(t*7);
        double y=467+(265+h/2)*(1-enter+exit)+21*std::sin(11*t)*(1-home)
                 -53*struggle-82*kick-21*shrug+30*free;
        double tilt=-9+18*cross-9*home+8*struggle*std::sin(12*t)+21*kick-10*pull;
        double zoom=.74+.13*enter+.26*home+.32*free;
        Pose pose;
        pose.shrug=shrug;
        pose.transform.translate(x,y);
        pose.transform.scale(zoom,zoom);
        double glance=pulse(19.25,20.19,t);
        pose.transform.rotate(tilt+glance*10-shrug*6);
        double first=pulse(7.65,8.74,t),second=pulse(9.45,10.56,t);
        pose.left={-145-123*first-44*free,10-79*shrug-46*kick-113*first};
        pose.right={145+123*second,-33-15*std::sin(4*t)-57*second};
        double reach=ease(14.91,15.92,t);
        pose.right+=(QPointF(73+68*pull,76-43*pull)-pose.right)*reach;
        pose.right+=(QPointF(192+22*kick,3-63*shrug-65*kick)-pose.right)*ease(17.62,18.22,t);
        return pose;
    }

    void showTech(QPainter &p,const Pose &pose,double t) const;
    void knots(QPainter &p,double t,const Pose &pose,bool front) const;
    static void display(QPainter &p,double t);
    void later(QPainter &p,double t) const;
};

// Each turn of the knot has a loop behind the bug and a crossing in
// front. Stagger the wraps and let the last turn spring away first.
inline void DnsScene::knots(QPainter &p,double t,const Pose &pose,bool front) const {
    using namespace dns_art;
    const double unwind=ease(17.76,18.84,t);
    for(int i=0;i<8;i++){
        double start=8.61+i*.706;
        double amount=ease(start,start+.97,t)*(1-ease(17.76+.068*(7-i),18.41+.065*(7-i),t));
        if(amount<.003)continue;
        const double sign=i%2?1:-1;
        const double shake=8*std::sin(9*t+i*1.7);
        const double angle=sign*(13+seed(i)*29+2*shake*.35+unwind*93);
        const double radius=149+8*(i%5)+67*unwind;
        const double dy=(i%3-1)*23+6*std::cos(i+t*8);
        QPainterPath path;
        if(!front){
            p.save();
            p.rotate(angle);
            path.moveTo(-radius,dy);
            path.cubicTo(-radius-48,-177-i*7,radius+26,-206+shake,radius,dy);
            path.cubicTo(radius-18,210+i*6,-radius-25,247-i*8,-radius,dy);
            p.setOpacity(amount);
            cable(p,path,colors[i],17+3*(i%2));
            p.restore();
        }else{
            // Keep the eyes visible even when the arms and belt disappear.
            const bool high=i==2||i==5||i==7;
            const double mid=high?-68-(i%3)*24:38+i*12;
            const double startY=mid+sign*(i*10+21);
            const double endY=mid-sign*(25+i*10);
            const double drift=sign*330*unwind;
            QPolygonF ribbon;
            for(int j=0;j<=56;j++){
                double f=j*amount/56.;
                double u=sign>0?f:1-f,v=1-u;
                double x=-radius+2*radius*u-33*std::sin(6.283*u)+drift;
                double y=startY*v*v*v+3*v*u*(mid+shake*.72)+endY*u*u*u;
                y+=(high?-1:1)*19*std::sin(u*3.14159);
                QPointF point(x,y);
                QPointF scenePoint=pose.transform.map(point);
                point+=(ripple(scenePoint,u,t)-scenePoint)*.5;
                ribbon.append(point);
            }
            path.addPolygon(ribbon);
            p.save();
            p.setOpacity(1-unwind);
            cable(p,path,colors[i],16+2*(i%3));
            if(amount<.985 || i==4 || i==6)plug(p,ribbon.last(),sign*86,colors[i],.69);
            if(i%3==0 && amount>.98)packet(p,ribbon,.48+.39*std::sin(t*3.3+i),true);
            p.restore();
        }
    }
}

inline void DnsScene::showTech(QPainter &p,const Pose &pose,double t) const {
    using namespace dns_art;
    p.save();
    p.setTransform(pose.transform,true);
    halo(p,{0,5},259,QColor(4,9,26,207));
    knots(p,t,pose,false);
    const double loose=ease(8.44,9.32,t);
    const double free=ease(17.76,18.9,t);
    const double wave=pose.shrug;
    const double tug=pulse(16.22,17.78,t);
    const bool alarm=t>8.33 && t<19.02;
    int look=t<7.4?1:t<8.86?-1:t<11.12?1:t<14.52?(std::sin(t*7)>0?1:-1):t<20.34?1:0;
    double feet=std::sin(t*(alarm?33:16))*(1-free);
    arm(p,-1,pose.left,wave);
    arm(p,1,pose.right,wave);
    double swing=std::sin((t-8.72)*6.2)*std::exp(-.18*std::max(0.,t-9.2));
    QPointF meter=pose.right+QPointF(18,-42);
    meter+=(QPointF(-111+64*swing,181-34*swing*swing)-meter)*loose;
    if(t<18.77){
        // The tester slips out of the right hand and hangs from the tool belt.
        p.save();
        p.setOpacity(1-free);
        QPainterPath leash;
        leash.moveTo(71-142*loose,89);
        leash.quadTo(229-353*loose,140,meter.x(),meter.y()-63);
        cable(p,leash,QColor(117,148,163),6);
        p.restore();
    }
    tech(p,t,look,feet,wave,alarm);
    if(t<18.77){
        p.save();
        p.setOpacity(1-free);
        tester(p,meter,loose*(-17-23*swing)-9,t);
        p.restore();
    }
    const double pinned=ease(10.58,12.71,t)*(1-ease(17.75,18.64,t));
    mitten(p,pose.left,-1,wave,-wave*4);
    if(t<14.91)mitten(p,pose.right,1,0);
    knots(p,t,pose,true);
    if(t>=14.21){
        // The yellow boot peeks out of the knot. Pull out a little more
        // with each tug, then hold up the entire short lead in one hand.
        const double reveal=ease(14.21,14.96,t);
        const double out=ease(17.64,18.25,t);
        const double jerk=tug*(1+.13*std::sin(26*t));
        QPointF hand=pose.right+QPointF(9*std::sin(26*t)*tug,0);
        p.save();
        p.translate(QPointF(75,89)*(1-ease(15.23,15.91,t))+hand*ease(15.23,15.91,t));
        const double growth=reveal*(.54+.31*out+.11*jerk);
        p.scale(growth,growth);
        p.rotate(21*(1-out)+jerk*9);
        patchCord(p,{0,0},t);
        p.restore();
    }
    if(t>=14.91)mitten(p,pose.right,1,.31*wave);
    if(pinned>.4){
        for(int s:{-1,1}){
            double y=-151+3*std::sin(21*t+s);
            line(p,cream,4);
            p.drawLine(QPointF(s*91,y),QPointF(s*110,y-22));
            p.drawLine(QPointF(s*99,y+12),QPointF(s*128,y+3));
        }
    }
    if(t>17.74 && t<18.43){
        double u=(t-17.74)/.69;
        p.setOpacity(1-u);
        for(int i=0;i<16;i++){
            p.rotate(22.5);
            line(p,i%2?yellow:cream,7-5*u);
            p.drawLine(QPointF(164+68*u,0),QPointF(204+124*u+seed(i)*33,0));
        }
    }
    p.restore();
}

inline void DnsScene::display(QPainter &p,double t) {
    using namespace dns_art;
    double arrive=ease(5.15,5.64,t)*(1-ease(23.41,23.95,t));
    if(arrive<=0)return;
    p.save();
    double title=ease(20.35,20.83,t);
    p.translate(0,143-36*title-228*(1-arrive));
    p.setOpacity(arrive);
    double x=192+153*title,y=37+18*title;
    QColor led=t>17.76?mint:t>8.32?QColor(255,113,102):QColor(104,218,255);
    plate(p,{-x-5,-y-4,2*x+10,2*y+14},ink,15);
    plate(p,{-x,-y,2*x,2*y},blend(-y,y,QColor(93,119,144),QColor(45,63,93)),12);
    plate(p,{-x+8,-y+7,2*x-16,2*y-14},ink,8);
    for(int s:{-1,1}){
        oval(p,{s*(x-28),0},7,7,led);
        halo(p,{s*(x-28),0},23,QColor(led.red(),led.green(),led.blue(),120));
    }
    if(title>.5){
        lettering(p,{-x+44,-y,2*x-88,2*y},"IT'S ALWAYS DNS.",63,cream);
    }else{
        const QString text=t<8.32?"LINK TEST":t<10.12?"RETRY 01":t<12.5?"RETRY 02":t<17.76?"NO LINK":"ONLINE";
        label(p,{-144,-28,288,56},34,led,text);
    }
    p.restore();
}

inline void DnsScene::later(QPainter &p,double t) const {
    using namespace dns_art;
    p.save();
    double u=ease(24.49,24.83,t)*(1-ease(26.57,26.93,t));
    p.translate(0,405+h/2+68-173*u);
    plate(p,{-363,-45,726,90},ink,16);
    plate(p,{-358,-40,716,80},QColor(32,48,75),12);
    p.setRenderHint(QPainter::SmoothPixmapTransform,false);
    p.drawImage(QRectF(-341,-31,71,62),bug_art::beetle(0,0,false,1,t>26.17&&t<26.37?2:0));
    lettering(p,{-251,-37,586,74},t<25.27?"Except when it isn't.":"Except when it isn't. Then it's DNS later.",27,cream,false);
    p.restore();
}
#endif
