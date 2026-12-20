// Render deadlines are presentation state, independent of simulation ticks.
// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <chrono>

class FramePacer {
 public:
    using Clock = std::chrono::steady_clock;
    using Delay = std::chrono::nanoseconds;

    // Call immediately before drawing. A zero delay reserves this frame.
    Delay Wait(int limit, Clock::time_point now) {
        if (limit <= 0) {
            fps_ = 0;
            return Delay::zero();
        }
        const int fps = limit < 15 ? 15 : (limit > 500 ? 500 : limit);
        const Delay interval(1000000000 / fps);
        if (fps == fps_ && now < next_) {
            return std::chrono::duration_cast<Delay>(next_ - now);
        }
        // Carry a small scheduler overshoot so the average stays on target.
        // After an expensive frame or a pause, never burst to catch up.
        if (fps != fps_ || now - next_ > interval / 8) next_ = now;
        fps_ = fps;
        next_ += std::chrono::duration_cast<Clock::duration>(interval);
        return Delay::zero();
    }

 private:
    int fps_ = 0;
    Clock::time_point next_{};
};
