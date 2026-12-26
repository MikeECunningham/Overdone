// A level is earned immediately. Choices wait for the recipient to see them.
// Rewards use thousandths of XP so fractional combat hits survive a save.
// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>

namespace FriendlyProgression {
constexpr int kStartingLuck = 6;
constexpr int kMaxLevel = 100000;
constexpr double kLevelGain = .0025;

enum class LevelPace { Standard,
                       Continuous };

struct LevelProgress {
    int level = 0;
    int pending = 0;
    int64_t xp = 0;

    static int64_t Target(int earned, int participants, LevelPace pace = LevelPace::Standard) {
        const int64_t price = pace == LevelPace::Continuous ? 20LL * (earned + 1) : 75LL + 25LL * earned;
        return price * std::max(1, participants) * 1000;
    }
    // Sum of consecutive thresholds. Binary search keeps large rewards cheap,
    // even when a mod has given an encounter an unusually large budget.
    int64_t Cost(int count, int participants, LevelPace pace) const {
        return (Target(level, participants, pace) + Target(level + count - 1, participants, pace)) * count / 2;
    }
    int Add(double amount, int participants, LevelPace pace = LevelPace::Standard, bool kill = false) {
        if (!std::isfinite(amount) || amount == 0 || level == kMaxLevel) return 0;
        if (kill && amount > 0 && pace == LevelPace::Continuous) {
            // A one-point enemy pays 20 XP. Cover the whole opening target
            // for a pooled party too, preserving all XP earned from hits.
            amount *= 2;
            if (level == 0) amount = std::max(amount, Target(0, participants, pace) / 1000.);
        }
        const int64_t delta = std::llround(std::max(-1.e12, std::min(1.e12, amount)) * 1000.);
        xp = std::max<int64_t>(0, xp + delta);
        if (delta <= 0 || xp < Target(level, participants, pace)) return 0;
        int low = 1, high = kMaxLevel - level;
        while (low < high) {
            const int mid = (low + high + 1) / 2;
            if (Cost(mid, participants, pace) <= xp)
                low = mid;
            else
                high = mid - 1;
        }
        xp -= Cost(low, participants, pace);
        pending += low;
        level += low;
        if (level == kMaxLevel) xp = 0;
        return low;
    }
};
}  // namespace FriendlyProgression
