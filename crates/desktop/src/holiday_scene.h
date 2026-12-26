#ifndef LINXTERM_HOLIDAY_SCENE_H
#define LINXTERM_HOLIDAY_SCENE_H

#include "holiday_art.h"
#include <array>

// The date is chosen by the window when the effect starts. Neither clock
// in the New Year scene is connected to the computer's actual clock.
class HolidayScene {
public:
    double duration() const {return january?35.:36.;}
    double stillTime() const {return january?30.46:27.65;}
    double lastMove() const {return moved;}
    bool empty() const {return source.isNull();}
    int yearShown(double t) const {
        if(t<9.75)return 1999;
        if(t<18.24)return 1900;
        if(t<18.63)return 2000;
        if(t>=22.06)return year;
        return 2000+int((year-2000)*bug_art::ease(18.63,22.06,t));
    }
    void prepare(const QImage &picture,bool newYear,int localYear){
        source=picture.convertToFormat(QImage::Format_RGB32);
        january=newYear;
        year=localYear;
        scale=std::min(source.width()/1320.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        bounds=QRectF(-w/2,405-h/2,w,h);
        moved=-10;
        touches={};
        output=QImage(source.size(),QImage::Format_RGB32);
        if(!january){
            for(int i=0;i<8;i++)team[i]=picnic_art::ant(i,false);
            for(int i=0;i<2;i++){
                back[i]=QImage(source.size(),QImage::Format_RGB32);
                back[i].fill(holiday_art::ink.rgb());
                QPainter p(&back[i]);
                view(p);
                holiday_art::village(p,bounds,i!=0);
            }
        }else{
            back[0]=QImage(source.size(),QImage::Format_RGB32);
            back[0].fill(holiday_art::ink.rgb());
            QPainter p(&back[0]);
            view(p);
            city(p);
        }
    }

    void touch(double x,double y,double t){
        if(january?(t<22.38 || t>32.55):(t<.54 || t>33.54))return;
        moved=t;
        if(t-touches.back().at<(january?.27:.085))return;
        std::rotate(touches.begin(),touches.begin()+1,touches.end());
        touches.back()={bounds.topLeft()+QPointF(x*w,y*h),t};
    }

    const QImage &frame(double t){
        if(empty() || t<=.16 || t>=duration()-.14)return source;
        QPainter p(&output);
        p.drawImage(0,0,back[0]);
        if(!january && t>22.61){
            p.setOpacity(bug_art::ease(22.61,24.01,t));
            p.drawImage(0,0,back[1]);
            p.setOpacity(1);
        }
        view(p);
        if(january)newYear(p,t);
        else christmas(p,t);
        return output;
    }
private:
    struct Touch {QPointF point; double at=-10;};
    std::array<Touch,9> touches;
    std::array<QImage,8> team;
    std::array<QImage,2> back;
    QImage source,output;
    QRectF bounds;
    bool january=false;
    int year=0;
    double w=0,h=0,scale=1,moved=-10;

    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(-bounds.topLeft());
        p.setRenderHint(QPainter::Antialiasing);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
    }

    void tree(QPainter &p,double t) const;
    void snow(QPainter &p,double t) const;
    void christmas(QPainter &p,double t) const;
    void city(QPainter &p) const;
    void newYear(QPainter &p,double t) const;
    void clockFace(QPainter &p,double t) const;
    void fireworks(QPainter &p,double t) const;
};

// The picture folds in six horizontal sections. At the end the folds
// open in the opposite order, each section returning to the same pixels.
inline void HolidayScene::tree(QPainter &p,double t) const {
    using namespace holiday_art;
    double shake=arc(31.18,31.69,t)*std::sin(43*t);
    double glow=ease(22.61,24.1,t);
    halo(p,{0,412},473,QColor(255,203,72,int(glow*144)));
    plate(p,{-43,460,86,222},ink,9);
    plate(p,{-35,473,70,204},QColor(130,63,47),7);
    for(int i=0;i<6;i++){
        double y=201+76*i,wide=101+44*i;
        p.save();
        p.translate((22-3*i)*shake,y);
        double on=ease(22.65+.196*(5-i),22.97+.196*(5-i),t);
        face(p,{{0,-77},{wide,52},{wide*.57,44},{wide*.7,73},{wide*.2,58},
                {0,79},{-wide*.44,53},{-wide*.78,71},{-wide*.69,48},{-wide,57}},
                blend(-56,71,QColor(13,122,98),QColor(8,61,74)),ink,6);
        curve(p,{-wide*.8,32},{0,84},{wide*.8,32},ink,8);
        curve(p,{-wide*.8,32},{0,84},{wide*.8,32},gold,3);
        int n=4+i*2;
        for(int j=0;j<n;j++){
            double u=j*2./(n-1)-1;
            QPointF pt(u*wide*.8,62-26*u*u);
            const QColor bulbs[]={ruby,mint,gold,blue,QColor(255,141,182)};
            QColor c=bulbs[(i+j)%5];
            disc(p,pt,13,ink);
            disc(p,pt,9,c.darker(174));
            if(on>0){
                p.setOpacity(on);
                light(p,pt,10,c);
                QColor shine=c;
                shine.setAlpha(170+int(52*std::sin(t*4-j+i)));
                halo(p,pt,37,shine);
                disc(p,pt-QPointF(2,2),5,white);
                p.setOpacity(1);
            }
        }
        for(int j=0;j<3;j++){
            double x=wide*((j-1)*.46+.13*std::sin(i*3+j));
            double z=11+13*std::sin(i*6+j);
            line(p,ink,4);
            p.drawLine(QPointF(x,z-17),QPointF(x,z));
            outline(p,{x,z},16,j==1?gold:ruby);
            disc(p,{x-4,z-3},4,white);
        }
        p.restore();
    }
    for(int i=0;i<6;i++){
        double fold=ease(.53+i*.31,2.99+i*.31,t)*(1-ease(33.53+(5-i)*.104,35.28+(5-i)*.104,t));
        if(fold>=1)continue;
        QRectF dst(-w/2,bounds.top()+h*i/6,w,h/6+.46);
        QPointF target(0,217+i*76);
        p.save();
        p.translate(dst.center()*(1-fold)+target*fold);
        p.rotate((i%2?1:-1)*std::sin(fold*3.14159)*9);
        double width=w+(189+88*i-w)*fold,height=dst.height()*(1-fold)+52*fold;
        p.setOpacity(1-ease(.62,1,fold));
        QRectF band(-width/2,-height/2,width,height);
        if(fold>.01)plate(p,band.adjusted(-5,-6,5,6),ice,4);
        p.drawImage(band,source,QRectF(0,source.height()*i/6.,source.width(),source.height()/6.));
        p.restore();
    }
}

inline void HolidayScene::snow(QPainter &p,double t) const {
    using namespace holiday_art;
    p.save();
    p.setOpacity(ease(.16,1.48,t)*(1-ease(33.57,35.85,t)));
    for(int i=0;i<275;i++){
        double size=1.6+seed(103+i)*3.9;
        double y=bounds.top()+std::fmod(h*seed(71+i)+t*(37+16*size),h);
        QPointF at(w*(seed(i)-.5)+21*std::sin(1.37*t+i),y);
        QPointF push;
        for(const auto &g:touches){
            double age=t-g.at;
            if(age<0 || age>1.11)continue;
            QPointF d=at-g.point;
            double power=std::max(0.,1-std::hypot(d.x(),d.y())/361);
            push+=QPointF(-d.y()+45,d.x()-52)*(.43*power*arc(0,1.11,age));
        }
        at+=push;
        if(i%15==0)star(p,at,.44);
        else disc(p,at,size,QColor(251,251,255,135+i%117));
    }
    p.restore();
}


inline void HolidayScene::christmas(QPainter &p,double t) const {
    using namespace holiday_art;
    tree(p,t);
    double fly=ease(5.04,10.37,t);
    double leave=ease(33.21,34.62,t);
    double bx=-437+(w/2+1043)*(1-fly);
    double by=685-392*arc(4.96,10.09,t)-171*(1-fly)+586*leave;
    double hit=arc(9.84,10.61,t);
    double present=ease(16.92,17.83,t);
    double open=ease(18.67,19.48,t);
    double press=ease(22.29,22.61,t)*(1-ease(22.94,23.41,t));
    double again=ease(31.04,31.21,t)*(1-ease(31.41,31.8,t));
    double lightUp=ease(23.79,24.18,t);
    double shock=arc(21.33,23.86,t);
    double head=ease(10.39,11.31,t);
    double pile=ease(31.44,32.09,t);
    double arrive=ease(11.77,12.74,t);
    double toss=ease(14.72,16.14,t);
    double spring=arc(14.72,16.14,t);

    if(t>5.04){
        // A team of ants in antlers flies the sleigh across the tree.
        p.save();
        p.translate(bx,by+19*hit);
        p.rotate(9*std::sin(fly*6.28)-6*hit);
        curve(p,{-122,-74},{-362,12},{-601,-54},ink,8);
        curve(p,{-122,-74},{-362,12},{-601,-54},gold,4);
        for(int j=0;j<4;j++){
            p.save();
            p.translate(-242-119*j,-47+22*std::sin(t*5+j));
            reindeer(p,team[(int(t*17)+j)%8],t);
            p.restore();
        }
        p.save();
        p.translate(1,-24-28*shock-16*arc(14.41,15.08,t));
        p.scale(1.73,1.73);
        fubar_art::beetle(p,t,t>24.45?0:1,shock>.4 || pile>0,0);
        santaHat(p,t);
        scarf(p);
        p.restore();
        sleigh(p);
        p.restore();
        if(t>10.41){
            double handUp=arrive*(1-ease(15.16,16.04,t));
            QPointF hand(bx+149+31*handUp,by-112-118*handUp-113*shock+shock*25*std::sin(t*34));
            curve(p,{bx+91,by-132},{bx+171,by-93},hand,ink,45);
            curve(p,{bx+91,by-132},{bx+171,by-93},hand,QColor(130,219,52),29);
            p.save();
            p.translate(hand);
            p.scale(1.62,1.62);
            glove(p,{0,0},-18+13*shock);
            p.restore();
            if(arrive>0 && leave<1){
                QPointF held=hand+QPointF(7,-66);
                QPointF at=held*(1-toss)+QPointF(0,164)*toss-QPointF(0,209*spring);
                double radius=arrive*(1-leave)*(51+9*spring+4*std::sin(t*4)*lightUp);
                goldenStar(p,at,radius,720*toss,t>23.84);
                if(lightUp>0 && !leave){
                    for(int j=0;j<8;j++){
                        double a=j*.7854;
                        star(p,at+QPointF(std::cos(a),std::sin(a))*75,lightUp*(.52+.21*std::sin(j+t*6)));
                    }
                }
            }
        }
    }

    if(head>0){
        QPointF hamster(411,472+572*(1-head+leave)-27*arc(10.88,11.62,t));
        hamster+=layer8_art::hops(ease(20.17,21.24,t)*(1-ease(23.14,24.06,t)),{-107,0},3);
        p.save();
        p.translate(hamster);
        p.scale(1.2,1.2);
        fubar_art::hamster(p,t,t<23.96 || t>29?-1:0,arc(19.45,20.39,t)+arc(31.19,31.98,t),3*std::sin(t*3));
        for(int s:{-1,1}){
            outline(p,{s*105.,-72},31,ruby,6);
            wool(p,{s*109.,-73},16);
        }
        plate(p,{-96,84,190,24},ink,9);
        plate(p,{-92,88,182,16},ruby,7);
        for(int k=0;k<6;k++)plate(p,{-82.+29*k,88,11,16},white);
        p.restore();
        QPointF gift(94,666+(1-present+leave)*372);
        if(present>0){
            p.save();
            p.translate(gift);
            p.scale(.82,.82);
            if(open<1){
                p.save();
                p.setOpacity(1-ease(.42,1,open));
                parcel(p,open);
                p.restore();
            }
            if(open>0){
                p.scale(open,open);
                layer8_art::button(p,press+again);
            }
            p.restore();
        }
        double reach=ease(21.04,21.77,t)*(1-ease(23.04,23.4,t));
        QPointF paw=hamster+QPointF(-121,148);
        paw+=(gift+QPointF(27,-139+47*press-13*arc(21.82,22.3,t))-paw)*reach;
        layer8_art::arm(p,hamster+QPointF(-89,114),paw);
        if(t>28.31 && t<31.72){
            double climb=ease(28.31,30.92,t);
            p.save();
            p.translate(419-325*climb,741-188*climb-93*arc(28.31,30.92,t)+37*again+316*ease(31.24,31.61,t));
            p.rotate(-125*arc(31.23,31.72,t));
            reindeer(p,team[int(t*19)%8],t);
            p.restore();
        }
    }
    if(t>31.21){
        // The smallest ant takes a turn and shakes snow onto both of them.
        for(int i=0;i<84;i++){
            double fall=std::clamp((t-31.21-.34*seed(i))/.61,0.,1.);
            if(fall<=0 || fall>=1)continue;
            double x=(i%2?1:-1)*(314+271*seed(i+32));
            disc(p,{x,224+fall*fall*479},9+41*fall,white);
        }
        for(int s:{-1,1}){
            p.save();
            p.translate(s*426,732+375*leave);
            for(int k=0;k<9;k++){
                double x=(k-4)*45.;
                double r=pile*(98-std::abs(x)*.23);
                if(r>0)wool(p,{x,47-(132-std::abs(x)*.34)*pile},r);
            }
            p.restore();
        }
    }
    snow(p,t);
    banner(p,"Merry Christmas!",70,ease(24.31,25.03,t)*(1-ease(33.13,33.66,t)),ruby);
}


// Annual celebration with a literal Y2K bug. The scene always starts on
// 31 December 1999, but ends on 1 January of the host's local year.
inline void HolidayScene::city(QPainter &p) const {
    using namespace holiday_art;
    plate(p,bounds,blend(bounds.top(),713,QColor(13,13,51),QColor(114,45,107)));
    for(int i=0;i<164;i++)
        disc(p,{(seed(i)-.5)*w,bounds.top()+h*.62*seed(i+601)},.7+1.3*seed(i+372),ice);
    for(int row=0;row<2;row++)for(int i=0;i<w/95+1;i++){
        double x=bounds.left()+i*95+19*row,y=309+159*row+211*seed(i+51*row);
        QColor color=row?ink:QColor(42,39,83);
        plate(p,{x,y,94,bounds.bottom()-y},color);
        plate(p,{x+19,y-24,52,28},color);
        plate(p,{x+42,y-68,5,46},color);
        disc(p,{x+45,y-67},4,ruby);
        for(int k=0;k<4;k++)for(int j=0;j<17;j++){
            double b=seed(i*37+17*k+j);
            if(b>.37)plate(p,{x+9+k*21,y+14+j*28,12,17},b>.81?gold:steel,2);
        }
    }
    plate(p,{bounds.left(),694,w,bounds.bottom()-694},ink);
    plate(p,{bounds.left(),714,w,27},steel);
    plate(p,{bounds.left(),714,w,7},gold);
    for(double x=bounds.left();x<bounds.right();x+=93){
        plate(p,{x,741,83,161},blend(741,815,QColor(49,48,88),ink));
        disc(p,{x+13,753},4,steel);
    }
}

inline void HolidayScene::fireworks(QPainter &p,double t) const {
    using namespace holiday_art;
    auto launch=[&](QPointF peak,double age,int variant,double size){
        if(age<-.59 || age>1.54)return;
        const QColor colors[]={gold,mint,QColor(255,98,118),QColor(147,191,255),QColor(245,149,255)};
        QColor c=colors[variant%5];
        if(age<0){
            QPointF flare=peak+QPointF(39,690-peak.y())*(age*age/.3481);
            line(p,c,4);
            p.drawLine(flare,flare+QPointF(8,45));
            light(p,flare,6,c);
            return;
        }
        p.save();
        double f=1-std::exp(-2.65*age);
        p.setOpacity(1-ease(.5,1.54,age));
        halo(p,peak,size*.83,QColor(c.red(),c.green(),c.blue(),int(151*(1-f))));
        for(int i=0;i<65;i++){
            double a=6.28318*i/65+.135*variant;
            QPointF v=QPointF(std::cos(a),std::sin(a))*size*(.36+.67*seed(i+variant));
            auto point=[&](double u){return peak+v*(1-std::exp(-2.65*u))+QPointF(0,89*u*u);};
            line(p,i%4?c:white,2+3*seed(i));
            p.drawLine(point(age),point(std::max(0.,age-.128)));
            if(i%5==0)disc(p,point(age),2.8,white);
        }
        p.restore();
    };
    for(int j=0;j<9;j++){
        launch({(j%2?1:-1)*(w*.5-122-151*seed(j)),114+214*seed(j+3)},t-23.4-.97*j,j,212);
    }
    for(int j=0;j<int(touches.size());j++){
        if(touches[j].at>0)launch(touches[j].point,t-touches[j].at,j,138);
    }
}

inline void HolidayScene::clockFace(QPainter &p,double t) const {
    using namespace holiday_art;
    const bool vintage=t>=9.75 && t<18.24;
    const double loosen=arc(15.41,15.97,t)+arc(16.3,16.86,t)+arc(17.22,18.24,t);
    p.save();
    p.translate(0,294+88*ease(22.02,23.04,t));
    p.rotate(-3*arc(9.75,10.56,t)+2*loosen);
    QColor rim=vintage?QColor(193,133,76):steel;
    QColor number=vintage?QColor(255,218,149):white;
    plate(p,{-364,-215,728,441},ink,42);
    plate(p,{-351,-203,702,415},blend(-193,204,rim,ink.lighter(219)),31);
    plate(p,{-329,-178,658,365},ink,21);
    for(int s:{-1,1})for(int d:{-1,1}){
        outline(p,{s*331.,d*175.},10,gold);
        line(p,ink,2);
        p.drawLine(331*s-4,d*175,331*s+4,d*175);
    }
    QString date=t<9.75?"31 DECEMBER":"01 JANUARY";
    lettering(p,{-273,-173,546,63},date,42,vintage?gold:mint);
    const int shown=yearShown(t);
    QString digits=QString::number(shown).rightJustified(4,'0');
    for(int k=0;k<4;k++){
        double at=k<2?18.24:9.75;
        double spin=t>=18.63 && t<22.06 && k>1 ? std::fmod((t-18.63)*(k==3?8.:3.),1.) : 0;
        double flip=arc(at-.13,at+.13,t);
        p.save();
        p.translate(-222+k*148+(k<2?-29*loosen:0),-2+13*loosen*(k==1));
        p.rotate(k<2?-7*loosen:0);
        QRectF slot(-70,-97,140,194);
        plate(p,slot,vintage?QColor(63,39,32):QColor(26,36,67),13);
        p.save();
        p.setClipRect(slot);
        p.scale(1,1-.93*flip);
        p.translate(0,spin*194);
        lettering(p,slot,digits.mid(k,1),161,number);
        if(spin>0)lettering(p,slot.translated(0,-194),QString::number((digits.at(k).digitValue()+1)%10),161,number);
        p.restore();
        plate(p,{-70,-3,140,7},ink);
        for(int s:{-1,1})plate(p,{s*65.-4,-14,8,28},rim,3);
        p.restore();
    }
    int sec=std::clamp(55+int(std::floor(t-4.75)),54,59);
    QString caption=t<9.75?QString("23 : 59 : %1").arg(sec):t<12.06?"00 : 00 : 00":
                    t<18.24?"Y2K BUG":t<18.63?"2000":t<22.06?"CATCHING UP...":
                    QString("00 : 00 : %1").arg(int(t-9.75),2,10,QChar('0'));
    lettering(p,{-298,98,596,85},caption,55,vintage?gold:t<9.75?white:mint);
    // Attach the tape to the clock, below the repaired year.
    if(t>28.78){
        p.save();
        p.translate(-214,152);
        p.rotate(-3);
        p.setClipRect(QRectF(0,-44,428*ease(28.78,29.35,t),88));
        plate(p,{0,-35,428,70},QColor(252,217,125));
        lettering(p,{3,-36,422,66},"FIXED",45,ink);
        p.restore();
    }
    if(t>=12.06 && t<15.22){
        p.save();
        p.translate(-218+16*std::sin(t*9),137);
        face(p,{{0,-15},{-51,-15},{-51,-38},{-105,0},{-51,38},{-51,15},{0,15}},gold);
        p.restore();
    }
    p.restore();
}


inline void HolidayScene::newYear(QPainter &p,double t) const {
    using namespace holiday_art;
    bool vintage=t>=9.75 && t<18.24;
    double spin=ease(18.63,19.05,t)*(1-ease(21.71,22.06,t));
    double pull=arc(15.41,15.97,t)+arc(16.3,16.86,t)+arc(17.22,18.24,t);
    double old=ease(9.75,10.48,t)*(1-ease(18.24,18.63,t));
    double shock=arc(9.75,11.21,t);
    double climb=ease(14.42,15.27,t)*(1-ease(18.26,19.49,t));
    double drop=547*(1-ease(1.42,3.65,t)+ease(32.58,34.01,t));
    if(t>22.79)fireworks(p,t);
    if(old>0){
        plate(p,bounds,QColor(132,77,32,int(old*181)));
        for(int i=0;i<5;i++){
            double x=w*(seed(int(t*9)+i)-.5);
            plate(p,{x,bounds.top(),1.7,h},QColor(255,227,150,64));
        }
        for(int s:{-1,1}){
            double x=s*(w/2-31);
            plate(p,{x-31,bounds.top(),62,h},ink);
            for(double y=bounds.top()-54+std::fmod(302*t,54.);y<bounds.bottom();y+=54)
                plate(p,{x-16,y,32,31},QColor(230,193,133),6);
        }
    }
    p.save();
    p.translate(0,-(h+213)*(1-ease(.61,2.98,t)+ease(33.11,34.59,t)));
    clockFace(p,t);
    p.restore();

    QPointF bug(-468+53*climb-49*pull,706+drop-192*climb-54*shock-56*arc(18.24,18.72,t));
    p.save();
    p.translate(bug);
    p.scale(1.68,1.68);
    p.rotate(-9*pull+3*std::sin(t*5));
    fubar_art::beetle(p,t,t<12.06 || t>=14.45?1:0,shock>.1 || (t>12.13 && t<14.48),0);
    if(vintage){
        p.save();
        p.translate(0,-29);
        bowler(p);
        p.restore();
        moustache(p,{0,-44});
    }else partyHat(p,t);
    p.restore();
    // Turn a wrench against the stuck century wheels.
    if(climb>0){
        p.save();
        p.translate(-307,306+(1-climb)*304);
        p.rotate(37*pull);
        p.scale(climb,climb);
        plate(p,{-34,-34,68,66},ink,8);
        outline(p,{0,0},24,gold);
        plate(p,{-15,4,30,167},ink,8);
        plate(p,{-9,0,18,163},ice,5);
        face(p,{{-41,-31},{-20,-39},{-18,4},{16,4},{20,-36},{39,-27},{34,17},{0,47},{-34,17}},ice,ink,6);
        p.scale(1.5,1.5);
        glove(p,{0,84},7);
        p.restore();
    }else{
        p.save();
        p.translate(bug+QPointF(123-106*arc(12.72,14.42,t),-87-26*shock));
        p.scale(1.48,1.48);
        glove(p,{0,0},11);
        p.restore();
    }
    if(t>=13.31 && t<14.65){
        plate(p,{-592,244,219,93},ink,36);
        plate(p,{-584,252,203,77},white,32);
        face(p,{{-482,321},{-432,321},{-459,367}},white);
        lettering(p,{-578,252,192,72},"ME?",51,ink);
    }

    // He runs along the display with the tape, and back to his place.
    const double tape=ease(28.78,29.35,t);
    const double run=arc(26.92,28.56,t)+arc(28.78,29.35,t)+arc(29.5,30.6,t);
    QPointF ham(464,472+drop-44*shock+spin*13*std::sin(t*27)-15*run*std::abs(std::sin(t*17)));
    ham.rx()+=(-61+428*tape-464)*ease(26.92,28.56,t)*(1-ease(29.5,30.6,t));
    p.save();
    p.translate(ham);
    p.scale(1.11,1.11);
    fubar_art::hamster(p,t,t<31?-1:0,shock,4*std::sin(t*4));
    if(vintage){
        bowler(p);
        moustache(p,{0,53});
        line(p,gold,5);
        p.drawEllipse(QPointF(54,-3),36,36);
        curve(p,{89,-2},{154,68},{92,126},gold,4);
    }else{
        p.save();
        p.translate(0,27);
        partyHat(p,t);
        p.restore();
    }
    p.restore();
    if(t>4.75 && t<10.89){
        double extend=1-ease(9.75,10.89,t);
        p.save();
        p.translate(ham+QPointF(-4,63));
        p.rotate(9+68*(1-extend));
        plate(p,{-172*extend,-11,173*extend,22},ink,6);
        plate(p,{-167*extend,-6,163*extend,12},gold,4);
        outline(p,{-169*extend,1},18,ruby);
        p.restore();
    }
    // The hamster winds through the missed years. Later he secures the
    // repaired display with a conspicuously large piece of tape.
    QPointF hand=ham+QPointF(-104,133);
    double crank=ease(17.98,18.62,t)*(1-ease(22.06,22.52,t));
    if(crank>0){
        QPointF hub(311,432);
        QPointF handle=hub+QPointF(std::cos(t*14),std::sin(t*14))*63;
        outline(p,hub,37,gold);
        line(p,ink,29);
        p.drawLine(hub,handle);
        line(p,steel,16);
        p.drawLine(hub,handle);
        hand+=(handle-hand)*crank;
    }
    double reach=ease(28.12,28.75,t)*(1-ease(29.41,29.9,t));
    hand+=(QPointF(-211+428*tape,534-22*tape)-hand)*reach;
    layer8_art::arm(p,ham+QPointF(-76,105),hand);
    if(reach>0){
        outline(p,hand,41,gold);
        outline(p,hand,23,white);
    }
    banner(p,"Happy New Year!",86,ease(22.97,23.72,t)*(1-ease(32.53,33.23,t)),plum);
    // Flip the captured picture away and put its two halves back.
    double fold=ease(.16,2.61,t)*(1-ease(32.9,34.86,t));
    if(fold<1){
        for(int s:{-1,1}){
            double ht=h*.5*(1-fold);
            p.drawImage(QRectF(-w/2,405+(s<0?-h*.5:h*.5-ht),w,ht+.33),
                        source,QRectF(0,s<0?0:source.height()*.5,source.width(),source.height()*.5));
            if(fold>.01)plate(p,{-w/2,405+s*h*fold/2-4,w,8},gold);
        }
    }
}
#endif
