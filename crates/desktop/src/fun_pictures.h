#ifndef LINXTERM_FUN_PICTURES_H
#define LINXTERM_FUN_PICTURES_H

#include <QElapsedTimer>
#include <QImage>
#include <QThread>
#include <algorithm>
#include <cmath>
#include <condition_variable>
#include <deque>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <vector>

// Draws a scene's pictures ahead of time on a few cores, so that each is ready when the screen comes to it. A picture
// can take longer to draw than the screen gives it: up to 55 ms was measured where it gives 17. Every
// core has a scene of its own: a picture depends on nothing but the scene, its time and where the pointer went.
class FunPictures {
public:
    ~FunPictures() { stop(); }

    // `refresh` is the time between two refreshes as the screen says it, in seconds. The real one is measured from there.
    template <class Scene> void start(const Scene &scene, double duration, double refresh) {
        stop();
        at = std::make_shared<State>();
        at->duration = duration;
        at->said = at->refresh = refresh;
        at->fewest = std::max(1, int(std::lround(1 / 60. / refresh)));
        at->refreshes = at->fewest;
        // Two cores stay free for the window and for whatever else the computer does.
        at->cores = std::clamp(QThread::idealThreadCount() - 2, 1, 4);
        at->next = at->refreshes;
        at->clock.start();
        for (int i = 0; i < at->cores; ++i) {
            QThread *thread = QThread::create([state = at, own = scene]() mutable { draw(*state, own); });
            thread->start(QThread::LowPriority);
            threads.push_back(thread);
        }
    }
    void stop() {
        if (at) {
            const std::lock_guard<std::mutex> hold(at->lock);
            at->ended = true;
            at->wake.notify_all();
        }
        for (QThread *thread : threads) {
            thread->wait();
            delete thread;
        }
        threads.clear();
        at.reset();
    }
    bool running() const { return bool(at); }
    double now() const { return at ? at->clock.nsecsElapsed() / 1e9 : 0; }
    void touch(double x, double y, double time) {
        if (!at) return;
        const std::lock_guard<std::mutex> hold(at->lock);
        at->touches.push_back({x, y, time});
    }
    // Called at each refresh of the screen: the newest picture whose turn has come, if it was not shown yet.
    bool take(QImage &picture, double &time) {
        if (!at) return false;
        const std::lock_guard<std::mutex> hold(at->lock);
        // Pictures belong to numbered refreshes, not to moments: this is not called at even moments, and by a clock alone
        // a picture near the edge between two refreshes would stay for one too many now and then.
        const int passed = int(std::lround((now() - at->beat) / at->refresh));
        if (passed < 1) return false;
        at->number += passed;
        at->beat += passed * at->refresh;
        // Follows the screen's own rhythm. What a screen says of itself is rounded: 59 or 60 for 59.94.
        const double off = now() - at->beat;
        if (passed > 8) at->beat = now();
        else {
            at->beat += .1 * off;
            at->refresh = std::clamp(at->refresh + .004 * off, at->said * .8, at->said * 1.25);
        }
        auto after = at->ready.upper_bound(at->number);
        if (after == at->ready.begin()) {
            if (at->number - at->shown > at->refreshes) at->late += passed;
            return false;
        }
        --after;
        at->shown = after->first;
        picture = after->second.picture;
        time = after->second.time;
        ++at->count;
        at->ready.erase(at->ready.begin(), std::next(after));
        at->wake.notify_all();
        return true;
    }
    // For the window's check: how many pictures were shown, at how many refreshes one was missing, and the pace.
    int shown() const { return at ? at->count : 0; }
    int late() const { return at ? at->late : 0; }
    double pace() const {
        if (!at) return 0;
        const std::lock_guard<std::mutex> hold(at->lock);
        return 1 / (at->refresh * at->refreshes);
    }

private:
    struct Touch { double x, y, time; };
    struct Ready { QImage picture; double time; };
    struct State {
        std::mutex lock;
        std::condition_variable wake;
        QElapsedTimer clock;
        // By the number of the refresh each is for.
        std::map<int, Ready> ready;
        std::vector<Touch> touches;
        // The measured time between two refreshes, and the moment of the last one.
        double duration = 0, said = 1 / 60., refresh = 1 / 60., beat = 0, cost = 0;
        int number = 0, next = 1, shown = 0;
        int fewest = 1, refreshes = 1, cores = 1, drawing = 0, count = 0, late = 0;
        bool ended = false;
    };

    template <class S> static auto pass(S &s, const Touch &t, int) -> decltype(s.touch(t.x, t.y, t.time)) { s.touch(t.x, t.y, t.time); }
    template <class S> static auto pass(S &s, const Touch &t, long) -> decltype(s.touch(t.time)) { s.touch(t.time); }
    template <class S> static void pass(S &, const Touch &, ...) {}

    template <class Scene> static void draw(State &at, Scene &scene) {
        size_t told = 0;
        std::unique_lock<std::mutex> hold(at.lock);
        while (true) {
            at.wake.wait(hold, [&] { return at.ended || int(at.ready.size()) + at.drawing < at.cores + 1; });
            if (at.ended) return;
            for (; told < at.touches.size(); ++told) pass(scene, at.touches[told], 0);
            // Behind: the pictures that were missed are left out, and the pace stays even.
            if (at.next <= at.number) at.next += ((at.number - at.next) / at.refreshes + 1) * at.refreshes;
            const int number = at.next;
            const double time = at.beat + (number - at.number) * at.refresh;
            if (time >= at.duration) return;
            at.next += at.refreshes;
            ++at.drawing;
            hold.unlock();
            QElapsedTimer took;
            took.start();
            const QImage picture = scene.frame(time);
            const double cost = took.nsecsElapsed() / 1e9;
            hold.lock();
            --at.drawing;
            at.ready[number] = {picture, time};
            // An even pace that can be kept looks better than a faster one that cannot.
            at.cost += (cost - at.cost) * (at.cost == 0 ? 1 : .15);
            const double room = at.refresh * at.cores;
            if (at.cost > .85 * room * at.refreshes && at.refresh * at.refreshes < .1) ++at.refreshes;
            else if (at.refreshes > at.fewest && at.cost < .55 * room * (at.refreshes - 1)) --at.refreshes;
        }
    }

    std::shared_ptr<State> at;
    std::vector<QThread *> threads;
};
#endif
