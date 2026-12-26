#ifndef LINXTERM_PICNIC_SCENE_H
#define LINXTERM_PICNIC_SCENE_H

#include "picnic_art.h"
#include <QVariantMap>
#include <array>

class PicnicScene {
public:
    static constexpr double duration(){return 33.;}
    static constexpr double stillTime(){return 23.41;}
    static constexpr int colonySize(){return 240;}
    bool empty() const {return source.isNull();}
    double lastMove() const {return moved;}
    int iconCount() const {return icons.size();}

    void prepare(const QImage &picture,const QVariantMap &layout,QSize host){
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1280.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        bounds=QRectF(-w/2,405-h/2,w,h);
        output=QImage(source.size(),QImage::Format_RGB32);
        sky=QImage(source.size(),QImage::Format_RGB32);
        cloth=QImage(source.size(),QImage::Format_ARGB32_Premultiplied);
        cloth.fill(Qt::transparent);
        QPainter hills(&sky),blanket(&cloth);
        view(hills);
        view(blanket);
        picnic_art::meadow(hills,w,h);
        picnic_art::gingham(blanket,475+(bounds.bottom()-437)*.83,bounds.bottom()+1);
        moved=-10;
        icons.clear();
        const auto boxes=layout.value("icons").toList();
        if(!host.isEmpty()){
            double sx=double(source.width())/host.width(),sy=double(source.height())/host.height();
            for(int i=0;i+3<boxes.size();i+=4){
                QRect rect(qRound(boxes[i].toDouble()*sx),qRound(boxes[i+1].toDouble()*sy),
                           qRound(boxes[i+2].toDouble()*sx),qRound(boxes[i+3].toDouble()*sy));
                if(!rect.isEmpty() && source.rect().contains(rect))icons.append(rect);
            }
        }
        for(int i=0;i<16;i++)ants[i]=picnic_art::ant(i%8,i>=8);
    }

    void touch(double x,double y,double t){
        if(t<7.06 || t>27.64)return;
        pointer=bounds.topLeft()+QPointF(x*w,y*h);
        moved=t;
    }

    const QImage &frame(double t){
        using namespace picnic_art;
        if(empty() || t<=.18 || t>=32.91)return source;
        QPainter p(&output);
        p.drawImage(0,0,sky);
        view(p);
        for(int i=0;i<3;i++){
            double x=-391+286*i+74*std::sin(t*.18+i);
            cloud(p,{x,125.+23*(i%2)},i==0?1.11:.71);
        }
        double open=ease(.18,3.3,t)*(1-ease(30.53,32.91,t));
        unfold(p,open);
        if(t>30.6)return output;
        for(int i=0;i<6;i++)lunch(p,t,i);
        auto ride=motion(t);
        // Marching rows behind the wheels, then the near rows in front.
        if(t>14.1)parade(p,t,ride,false);
        if(t>1.36 && t<28.68)hamster(p,t,ride);
        if(t>14.1)parade(p,t,ride,true);
        if(t>22.11)notice(p,t,h);
        if(t>27.13 && t<30.58)lastCrumb(p,t);
        return output;
    }

private:
    struct Ride { double x,lift,tilt,bounce; };
    QImage source,output,sky,cloth;
    QList<QRect> icons;
    std::array<QImage,16> ants;
    QRectF bounds;
    QPointF pointer;
    double scale=1,w=0,h=0,moved=-10;

    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(-bounds.topLeft());
        p.setRenderHint(QPainter::Antialiasing);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
    }

    // Horizontal folds descend in sequence. A band of checks replaces each
    // strip of the window as the crease passes it on the way to the grass.
    void unfold(QPainter &p,double open) const {
        using namespace picnic_art;
        if(open>=1){
            p.drawImage(bounds,cloth);
            return;
        }
        const int count=40;
        auto heightAt=[&](double u){
            double pleat=std::sin(6.2831853*(u*4-open))*open*(1-open)*69;
            double y=bounds.top()+h*u;
            return y+(437-bounds.top())*open*(1-u)+pleat;
        };
        for(int i=0;i<count;i++){
            double u=double(i)/count,v=double(i+1)/count;
            double y=heightAt(u),dy=heightAt(v)-y;
            double x=(1-u)*(w/2-475)*open;
            QRectF to(-w/2+x,y,w-2*x,dy+1);
            double flip=ease(.08+.46*(1-u),.52+.46*(1-u),open);
            if(flip<1){
                QRectF from(0,u*source.height(),source.width(),source.height()/double(count));
                p.drawImage(to,source,from);
            }
            if(flip>0){
                p.save();
                double y0=(437-bounds.top())*scale;
                QRectF from(x*scale,y0+u*(cloth.height()-y0),cloth.width()-2*x*scale,(cloth.height()-y0)/count);
                p.setOpacity(flip);
                p.drawImage(to,cloth,from);
                p.restore();
            }
            int shade=int(102*flip*(1-flip)+15*std::sin(25*u)*4*open*(1-open));
            if(shade>0)plate(p,to,QColor(90,24,39,shade));
        }
    }

    // Walking ants spring away from the cursor. The ones supporting a
    // caster keep a foothold while the rest scatter and rejoin the line.
    void walker(QPainter &p,double t,QPointF pt,double size,int sign,int id,bool carry=false,bool fixed=false) const {
        if(pt.x()<-w/2-50 || pt.x()>w/2+50)return;
        double age=t-moved,turn=0;
        if(!fixed && age>=0 && age<1.45){
            QPointF delta=pt-pointer;
            double distance=std::hypot(delta.x(),delta.y());
            if(distance<192){
                double push=(1-distance/192)*(1-bug_art::ease(.23,1.45,age));
                if(distance<1)delta=QPointF(1,1);
                pt+=delta*(126*push/std::max(distance,1.));
                turn=(bug_art::seed(id)-.5)*107*push;
                if(push>.32)sign=delta.x()>0?1:-1;
            }
        }
        int frame=(int(t*24)+id*3)%8;
        p.save();
        p.translate(pt);
        p.rotate(turn);
        p.scale(size*sign,size);
        p.drawImage(QPointF(-52,-54),ants[frame+(carry?8:0)]);
        p.restore();
    }

    // One team per snack. The sixth item is the sandwich he gets to first.
    void lunch(QPainter &p,double t,int i) const {
        using namespace picnic_art;
        const QPointF places[]={{-425,552},{382,548},{-310,681},{475,671},{269,660},{-209,478}};
        const QPointF end=places[i];
        const double at=.45+.233*i;
        if(t<at || (i==5 && t>=7.26))return;
        double land=3.69+i*.44;
        double f=ease(at,land,t);
        double morph=ease(.34,.66,f);
        QPointF start(-w*.35+.14*w*i,bounds.top()+39);
        QRect rect;
        if(!icons.isEmpty()){
            rect=icons[i*(icons.size()-1)/5];
            start=bounds.topLeft()+QPointF(rect.center())/scale;
        }
        QPointF pt=start+(end-start)*f+QPointF(71*std::sin(i*5+f*5),-31)*std::sin(f*3.14159265);
        double grab=9.69+i*1.03;
        double pick=ease(grab,grab+.54,t);
        double go=ease(grab+.61,grab+3.37,t);
        int sign=end.x()<0?-1:1;
        if(go>=1)return;
        pt.rx()+=sign*(w/2+196-std::abs(end.x()))*go;
        pt.ry()-=pick*(43+5*std::sin(t*12+i));
        if(f>.96)ellipse(p,{pt.x(),end.y()+42},i==5?74:52,13,QColor(75,38,46,63));
        if(t>grab-2.6){
            for(int j=0;j<8;j++){
                double walk=ease(grab-2.53+.108*j,grab-.52+.08*j,t);
                double x0=sign*(w/2+64+j*24);
                double x=x0+(pt.x()-47+31*(j%4)-x0)*walk;
                double y=end.y()+19+(j/4)*19+6*std::sin(t*8+j)*(.9-.74*walk);
                walker(p,t,{x,y},.37,pick>.04?sign:-sign,101*i+j,pick>.04);
            }
        }
        p.save();
        p.translate(pt);
        p.rotate(std::sin(3.14159265*f)*(i%2?29:-27)+4*pick*std::sin(t*8+i));
        if(!rect.isEmpty() && morph<1){
            double width=rect.width()/scale+68*arc(.01,.74,f);
            plate(p,{-width*.56,-width*.56,width*1.12,width*1.12},paper,12);
            p.drawImage(QRectF(-width/2,-width/2,width,width),source,rect);
        }
        double growth=morph*(1+.29*arc(.58,.88,f)+.09*arc(land,land+.26,t));
        if(growth>.001){
            p.scale(growth,growth);
            if(i==0 || i==4)lemonade(p);
            else if(i==1 || i==2)berry(p);
            else sandwich(p,0);
        }
        p.restore();
    }

    Ride motion(double t) const {
        using namespace picnic_art;
        double roll=(w/2+241)*(1-ease(1.36,4.96,t));
        double heave=arc(18.48,19.06,t)+1.6*arc(19.28,19.86,t);
        double lift=ease(20.01,21.09,t);
        double step=std::clamp((t-21.39)/7.5,0.,1.);
        double x=roll+(w/2+725)*step*step;
        double sway=std::sin(t*6.8);
        return {x,heave*13+lift*(99+5*std::sin(t*13.6)),
                3.7*arc(3.87,5.47,t)-4*heave+lift*1.45*sway,
                std::sin(t*16)*arc(1.39,4.83,t)*3+5*heave};
    }

    void parade(QPainter &p,double t,const Ride &ride,bool front) const {
        using namespace picnic_art;
        constexpr int cols=30,rows=colonySize()/cols;
        double assemble=ease(18.19,20.07,t);
        for(int row=front?2:0;row<(front?rows:2);row++){
            for(int j=0;j<cols;j++){
                int id=row*cols+j;
                int side=j<cols/2?-1:1;
                double x=(j-14.5)*(28+row*1.4)+(row%2)*13;
                double delay=.032*std::abs(j-14.5)+row*.173+.4*seed(id);
                double f=ease(14.11+delay,17.78+delay,t);
                if(f<.001)continue;
                double away=side*(w/2+33+std::abs(x));
                double xx=ride.x+away+(x-away)*f;
                double yy=602+row*24.+2.2*std::sin(11*t+id*1.34);
                double size=.265+.017*row;
                // Four lead porters line up their hands with the casters.
                // Their neighbours fall in behind them to push.
                bool under=(row==0 && (j==9 || j==20)) || (row==1 && (j==12 || j==17));
                if(under){
                    size+=.26*assemble;
                    double wheel=row?704:686;
                    double axle=side*(row?73:146);
                    xx+=(ride.x+axle-xx)*assemble;
                    yy+=(wheel-ride.lift+size*43+ride.tilt*axle*.01745-yy)*assemble;
                }else{
                    yy+=34*(1-f)*std::sin(id+t*4.);
                }
                int facing=t>20 || (under && assemble>.2)?1:-side;
                bool pushing=row<=1 && std::abs(x)<182 && assemble>.2;
                walker(p,t,{xx,yy},size,facing,id,pushing,under && assemble>.7);
            }
        }
        if(!front)return;
        double ready=ease(16.1,18.28,t);
        double x=ride.x+465+(w/2+41-465)*(1-ready);
        double y=606+8*std::sin(12*t);
        if(x<w/2+86){
            p.save();
            p.translate(x,y-11);
            p.rotate(8+7*std::sin(9*t));
            flag(p,t);
            p.restore();
            walker(p,t,{x,y},.71,assemble>.85?1:-1,601,true,true);
        }
        for(double at:{18.48,19.28,20.01}){
            if(t<at || t>at+.61)continue;
            double f=(t-at)/.61;
            p.save();
            p.setOpacity(1-f);
            for(int sign:{-1,1})for(int j=0;j<3;j++){
                line(p,ink,9);
                QPointF a(sign*(174+43*f),615-ride.lift+j*19);
                QPointF b=a+QPointF(sign*(27+31*f),-23+j*14);
                p.drawLine(a,b);
                line(p,gold,5);
                p.drawLine(a,b);
            }
            p.restore();
        }
    }

    static constexpr std::array<double,6> bites={9.61,13.35,17.27,21.48,24.83,26.52};
    void hamster(QPainter &p,double t,const Ride &ride) const {
        using namespace picnic_art;
        if(ride.x>w/2+213)return;
        double nibble=0,chew=0;
        int eaten=0;
        for(double at:bites){
            nibble+=ease(at-.55,at,t)*(1-ease(at+.14,at+.54,t));
            chew+=arc(at+.14,at+1.32,t)*(.5+.5*std::sin((t-at)*24));
            if(t>at+.07)eaten++;
        }
        const double sunny=ease(5.56,6.4,t);
        const double grab=ease(7.26,8.54,t);
        const double reach=arc(6.93,8.26,t);
        const double swing=14*std::sin(t*6.2);
        const double headTilt=-7*reach+2*std::sin(t*2.6)+2*nibble;
        const double scaleDown=1-.048*eaten;
        QPointF food(-209,478-324);
        food+=(QPointF(0,125-53*nibble)-food)*grab;
        food.ry()-=reach*88;
        p.save();
        ellipse(p,{ride.x,688},185+ride.lift*.16,24,QColor(83,39,38,77));
        p.translate(ride.x,688-ride.lift);
        p.rotate(ride.tilt);
        p.translate(0,-688);
        chair(p,0,0,ride.bounce,std::min(0.,t-4.96)*196,false);
        p.translate(-reach*32,324+ride.bounce);
        QPointF left(-94-92*reach,96-76*reach),right(94,96);
        left+=(food+QPointF(-68*scaleDown,12)-left)*grab;
        right+=(food+QPointF(68*scaleDown,12)-right)*grab;
        sleeve(p,-1,left);
        sleeve(p,1,right);
        coat(p);
        foot(p,{-55,181+swing},.91,-1);
        foot(p,{55,181-swing},.91,1);
        p.save();
        p.translate(0,3*chew);
        p.scale(1+.045*chew,1-.025*chew);
        head(p,t,{-1+sunny,.3},0,.52,headTilt,false);
        p.rotate(headTilt);
        if(t<5.83){
            double fly=ease(4.27,5.83,t);
            p.save();
            p.translate(-fly*(w/2+225),-234*arc(4.27,5.83,t));
            p.rotate(-fly*464);
            cap(p);
            p.restore();
        }
        if(sunny>0){
            p.translate(0,-244*(1-sunny)+17*arc(6.4,6.72,t));
            p.scale(.26+.74*sunny,.26+.74*sunny);
            shades(p,arc(6.58,7.16,t)+arc(22.28,22.87,t));
        }
        p.restore();
        if(t>=7.26){
            p.save();
            p.translate(food);
            p.scale(scaleDown,scaleDown);
            p.rotate(-3+4*std::sin(t*3));
            sandwich(p,eaten);
            p.restore();
        }
        paw(p,left,22);
        paw(p,right,-22);
        for(double at:bites){
            if(t<at || t>at+.85)continue;
            double u=(t-at)/.85;
            p.setOpacity(1-u*u);
            for(int i=0;i<9;i++){
                double x=(i%2?1:-1)*(19+u*(40+seed(i+28)*73));
                double y=58+205*u*u-u*112*seed(i+530);
                ellipse(p,{x,y},3+seed(i)*3,4,i%3?gold:cream,1.8);
            }
        }
        p.restore();
    }

    void lastCrumb(QPainter &p,double t) const {
        using namespace picnic_art;
        double f=(t-27.13)/3.45;
        double x=-w/2-93+(w+186)*f;
        double y=728+6*std::sin(t*14);
        walker(p,t,{x,y},.82,1,800,true,true);
        p.save();
        p.translate(x,y-58);
        p.rotate(9*std::sin(t*10));
        face(p,{{-37,21},{-43,-8},{-13,-33},{15,-17},{44,-24},{39,22}},gold,ink,4);
        ellipse(p,{-14,-8},6,5,crust);
        ellipse(p,{13,7},7,6,crust);
        p.restore();
    }
};
#endif
