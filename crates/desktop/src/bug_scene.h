#ifndef LINXTERM_BUG_SCENE_H
#define LINXTERM_BUG_SCENE_H

#include "bug_art.h"
#include <QVariantMap>

// Fake virus eats only the in-memory window image. Work in reference pixels
// so a mouthful, a single step and the suction range scale together.
class BugScene {
public:
    bool empty() const { return source.isNull(); }
    double duration() const { return 21.; }
    double stillTime() const { return 5.6; }

    void prepare(const QImage &picture, const QVariantMap &bars, QSize window) {
        source = picture.convertToFormat(QImage::Format_RGB32);
        output = QImage(source.size(),QImage::Format_RGB32);
        board = QImage(source.size(),QImage::Format_RGB32);
        unit = std::min({std::sqrt(source.width()*source.height()/(1440.*810.)),
                         source.width()/630.,source.height()/420.});
        w = source.width()/unit;
        h = source.height()/unit;
        toolbar = bars.value("toolbar",0).toDouble()*h/window.height();
        status = bars.value("status",window.height()).toDouble()*h/window.height();
        QPainter pcb(&board);
        pcb.scale(unit,unit);
        bug_art::board(pcb,w,h);
        for (int i=0;i<5;++i)
            for (int j=0;j<6;++j)
                sprites[i][j] = bug_art::beetle(i,j%3-1,j>=3,0,0);
        plan();
    }

    void touch(double x, double y, double t) {
        if (t<1 || t>=sweep) return;
        if (t-moved>.22) dodgeStart = t;
        pointer = QPointF(x*w,y*h);
        moved = t;
    }
    double lastMove() const { return moved; }

    const QImage &frame(double t) {
        using namespace bug_art;
        if (t<=0 || t>=20.86) return source;
        QPainter p(&output);
        if (t < 1.12 || t >= 15.) {
            p.drawImage(0,0,source);
        } else {
            p.drawImage(0,0,board);
            if (t<bare) holes(p,t);
            if (t>=sweep) repair(p,t);
        }
        p.scale(unit,unit);
        if (t<15.) {
            int caught = 0;
            for(int i=bugs.size()-1;i>=0;--i)
                if (drawBug(p,i,t)) ++caught;
            if (t>=sweep) vacuum(p,nozzle(t),h,t,caught);
        } else {
            report(p,w,h,t);
            if (t>18.25) peek(p,t);
        }
        return output;
    }

private:
    struct Bug {
        double from, to, y, start, end, size;
        QPointF hideout;
    };
    static constexpr double bare = 9.55, sweep = 10.;
    QImage source, output, board, sprites[5][6];
    double w = 0, h = 0, unit = 1, toolbar = 0, status = 0;
    double moved = -20, dodgeStart = -20;
    QPointF pointer;
    int block = 1, columns = 0, rows = 0;
    QVector<Bug> bugs;
    QVector<float> eaten;

    // All times are absolute. A dropped frame cannot leave a missing bite,
    // and a still frame needs no preceding animation.
    QPointF trail(int i, double t) const {
        const Bug &b = bugs[i];
        double f = std::clamp((t-b.start)/(b.end-b.start),0.,1.);
        if (i==0) {
            double step = bug_art::ease(.06,.86,t);
            return {b.from + (b.to-b.from)*f + 33*std::sin(8*f),
                    toolbar - 36 + 70*step + b.y*f + 29*std::sin(16*f)};
        }
        return {b.from + (b.to-b.from)*f + 14*std::sin(14*f+i),
                b.y + 28*std::sin(8*f+i*2.75) + 13*std::cos(19*f+i)};
    }

    void plan() {
        using namespace bug_art;
        block = std::max(1,qRound(5*unit));
        columns = (source.width()+block-1)/block;
        rows = (source.height()+block-1)/block;
        eaten.fill(float(bare),columns*rows);
        const int lanes = std::clamp(qRound(h/85),5,18);
        const int sections = std::clamp(qRound(w/500),2,6);
        bugs.push_back({.23*w,.64*w,.52*h-toolbar,1.12,4.9,2.9,{.71*w,.62*h}});
        for(int j=0; j<lanes; ++j) {
            for(int k=0; k<sections; ++k) {
                int i = bugs.size();
                double left = k*w/sections-16, right = (k+1)*w/sections+16;
                bool reverse = seed(i+31)<.5;
                double from = reverse ? right : left;
                double to = reverse ? left : right;
                double y = (j+.5)*h/lanes;
                double delay = std::hypot(from/w-.28,y/h-.16);
                double start = 1.62+delay*2.15+seed(i+77)*2.38;
                double end = std::min(9.34,start+2.5+1.9*seed(i+52));
                bugs.push_back({from,to,y,start,end,1.4+seed(i+4)*.91,
                                {(k+.12+.76*seed(i+283))*w/sections,y}});
            }
        }
        // Each jaw closes on a cluster of square pixels. Store the first
        // bite of each block, with a ragged edge between successive bites.
        for (int i=0; i<bugs.size(); ++i) {
            const Bug &b = bugs[i];
            for(double at=b.start; at<=b.end+.1; at+=.112) {
                QPointF mouth = trail(i,at)+QPointF(0,9*b.size);
                double r = (i ? 42. : 26.) + 9*seed(i+int(at*90));
                int cx = qRound(mouth.x()*unit/block), cy = qRound(mouth.y()*unit/block);
                int radius = std::max(1,qRound(r*unit/block));
                for (int y=std::max(0,cy-radius-2);y<std::min(rows,cy+radius+3);++y) {
                    for (int x=std::max(0,cx-radius-2);x<std::min(columns,cx+radius+3);++x) {
                        int index = y*columns+x;
                        double dist = std::hypot(x-cx,y-cy)/radius;
                        if (dist < .91+seed(index)*.21)
                            eaten[index] = std::min(eaten[index],float(at+.09*dist));
                    }
                }
            }
        }
        // Loose islands break away from the nearest chewed edges. Two
        // passes keep the last fragments local even on very tall windows.
        for (int step : {1,-1}) {
            for (int k=0;k<eaten.size();++k) {
                int i = step>0 ? k : eaten.size()-1-k;
                if (eaten[i]<=8.6) continue;
                float nearTime = float(bare);
                if (step>0 ? i%columns>0 : i%columns<columns-1)
                    nearTime = eaten[i-step];
                if (i-step*columns>=0 && i-step*columns<eaten.size())
                    nearTime = std::min(nearTime,eaten[i-step*columns]);
                eaten[i] = std::min(eaten[i],float(std::max(8.6f,nearTime)+.035+.06*seed(i)));
            }
        }
    }

    // Run-lengths let the common unbroken parts of the window be copied
    // with a single blit. A dark bevel separates the glass from the board.
    void holes(QPainter &p, double t) const {
        for (int y=0; y<rows; ++y) {
            int start = 0;
            for(int x=0; x<=columns; ++x) {
                int i = y*columns+x;
                if (x<columns && eaten[i]>t) continue;
                if (x>start) {
                    QRect copy(start*block,y*block,(x-start)*block,block);
                    p.drawImage(copy.topLeft(),source,copy);
                }
                if (x<columns) {
                    bool edge = (x>0 && eaten[i-1]>t) || (x+1<columns && eaten[i+1]>t)
                             || (y>0 && eaten[i-columns]>t) || (y+1<rows && eaten[i+columns]>t);
                    if (edge || t-eaten[i]<.08)
                        p.fillRect(x*block,y*block,block,block,
                                   t-eaten[i]<.08 ? QColor("#ffcd57") : QColor("#060819"));
                }
                start = x+1;
            }
        }
    }

    double nozzle(double t) const { return -270+(w+540)*(t-sweep)/4.5; }

    // Each tile of the real picture lifts from the board and locks into
    // position with a brief mint flash behind the passing intake.
    void repair(QPainter &p, double t) const {
        int tile = block*8;
        for (int y=0; y<source.height(); y+=tile) {
            for (int x=0; x<source.width(); x+=tile) {
                int i = (y/tile)*columns + x/tile;
                double at = sweep + (x/unit+340)*4.5/(w+540) + .25*bug_art::seed(i);
                if (t<at) continue;
                double u = bug_art::ease(0,.31,t-at);
                QRect cell(x,y,std::min(tile,source.width()-x),std::min(tile,source.height()-y));
                if (u>=1) {
                    p.drawImage(cell.topLeft(),source,cell);
                } else {
                    QRectF target(cell);
                    target.setSize(target.size()*(.3+.7*u));
                    target.moveCenter(QRectF(cell).center()+QPointF(0,(1-u)*tile*.62));
                    p.drawImage(target,source,cell);
                    p.fillRect(target,QColor(70,255,219,int(220*(1-u))));
                }
            }
        }
    }

    QPointF position(int i, double t) const {
        using namespace bug_art;
        const Bug &b = bugs[i];
        QPointF pt = trail(i,t);
        double walk = ease(b.end-.15,std::min(10.,b.end+1.55),t);
        pt += (b.hideout-pt)*walk;
        pt += QPointF(46*std::sin(4*t+i),34*std::sin(6*t+i*5))*walk;
        double age = t-moved;
        if(age>=0 && age<1.) {
            QPointF away = pt-pointer;
            double distance = std::hypot(away.x(),away.y());
            if (distance<214) {
                double kick = ease(0,.14,t-dodgeStart)*(1-ease(.19,1.,age));
                if (distance<1) away = QPointF(1,0);
                pt += away*(kick*148*(1-distance/214)/std::max(1.,distance));
            }
        }
        return pt;
    }

    void crumbs(QPainter &p, int i, double t, const QPointF &pos) const {
        using namespace bug_art;
        int x = std::clamp(int(pos.x()*unit),0,source.width()-1);
        int y = std::clamp(int(pos.y()*unit),0,source.height()-1);
        QColor pixel = QColor::fromRgb(source.pixel(x,y));
        for(int j=0; j<9; ++j) {
            int k = i*61+j;
            double f = std::fmod(t*3.3+seed(k),1.);
            double size = (3+6*seed(k+200))*(1-f*f);
            QPointF point = pos+QPointF((seed(k+46)-.5)*175*f,16-215*f*(1-f)+45*f*f);
            QColor color = j%3 ? pixel : QColor("#ffba3e");
            p.fillRect(QRectF(point+QPointF(1,2),QSizeF(size,size)),QColor("#090b21"));
            p.fillRect(QRectF(point,QSizeF(size,size)),color);
        }
    }

    bool drawBug(QPainter &p, int i, double t) const {
        using namespace bug_art;
        const Bug &b = bugs[i];
        if (i && t<b.start-.23) return false;
        QPointF pt = position(i,t);
        double scale = b.size * (i ? ease(b.start-.23,b.start+.04,t) : 1.);
        double tilt = 8*std::sin(12*t+i);
        bool chew = t>=b.start && t<b.end+.1;
        if (chew) crumbs(p,i,t,pt);
        if (t>=sweep) {
            // Relate capture to a fixed point, so a running bug can never
            // reappear out of the intake after the counter has ticked up.
            double x = nozzle(t);
            double pull = ease(-275,-4,x-b.hideout.x());
            if (pull>=1) return true;
            pt += (QPointF(x,h/2)-pt)*pull;
            pt.ry() += 46*std::sin(6.28*pull);
            tilt += 535*pull;
            scale *= 1-pull*pull;
        }
        p.save();
        if (!i && t<1.) p.setClipRect(QRectF(0,toolbar,w,h-toolbar));
        p.translate(pt);
        p.rotate(tilt);
        double bob = .045*std::sin(t*31+i);
        p.scale(scale*(1+bob),scale*(1-bob));
        int stride = int(17*t+i)%4;
        int step = stride==3 ? 1 : stride;
        bool open = chew && std::fmod(t-b.start,.224)<.112;
        p.fillRect(-10,-3,21,16,QColor(4,5,21,85));
        if (i) {
            p.drawImage(-16,-14,sprites[i%5][step+(open ? 3 : 0)]);
        } else {
            int look = t<.52 ? -1 : 1;
            p.drawImage(-16,-14,beetle(0,step-1,open,look,t>.84 && t<.94 ? 3 : 0));
        }
        p.restore();
        return false;
    }

    void peek(QPainter &p, double t) const {
        using namespace bug_art;
        double f = ease(18.25,18.98,t)*(1-ease(20.48,20.86,t));
        double x = w*.74, y = status-1;
        p.save();
        p.setClipRect(QRectF(0,0,w,y));
        p.translate(x,y+56-85*f);
        p.rotate(-6+4*std::sin(5*t));
        p.scale(4,4);
        int look = t<19.26 ? -1 : t<19.87 ? 1 : 0;
        p.drawImage(-16,-14,beetle(0,int(t*6)%3-1,false,look,t>20 && t<20.23 ? 2 : 0));
        p.restore();
        if (f>.68) {
            for(int dx : {-39,39}) {
                p.fillRect(QRectF(x+dx-12,y-6,24,12),QColor("#100e26"));
                p.fillRect(QRectF(x+dx-8,y-4,16,6),QColor("#b4fa39"));
            }
        }
    }
};
#endif
