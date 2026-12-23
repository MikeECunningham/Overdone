// Session currencies. No dependence on a particular game mode or reward policy.
// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <algorithm>
#include <cmath>

namespace Currency {
// Fields are also the legacy Progression save layout. A pending balance can
// absorb losses but cannot pay for purchases until it is committed.
struct Wallet {
    static constexpr double kMaximum = 9007199254740991.0;  // 2^53 - 1
    double held = 0, pooled = 0, commit_amount = 0;
    unsigned commit_serial = 0;

    static bool Valid(double amount) {
        return std::isfinite(amount) && amount >= 0 && amount <= kMaximum;
    }
    // A scripted grant succeeds in full or leaves the account untouched.
    // Reserve room for pending rewards so a later commit cannot lose them.
    bool Credit(double amount, bool bank) {
        if (!Valid(amount) || amount > (kMaximum - held) - pooled) return false;
        auto& balance = bank ? held : pooled;
        if (amount > 0 && balance + amount == balance) return false;
        balance += amount;
        return true;
    }
    // XP awards also allow legacy signed corrections and saturation.
    void Earn(double amount, bool bank) {
        if (!std::isfinite(amount)) return;
        auto& balance = bank ? held : pooled;
        balance = std::max(0., std::min(double(kMaximum), balance + amount));
    }
    bool Spend(double amount) {
        if (!Valid(amount) || amount > held || (amount > 0 && held - amount == held)) return false;
        held -= amount;
        return true;
    }
    void Lose(double cost, bool use_committed) {
        if (cost <= 0 || !std::isfinite(cost)) return;
        const double from_pool = std::min(pooled, cost);
        pooled -= from_pool;
        if (use_committed) held = std::max(0.0, held - (cost - from_pool));
    }
    void Discard() { pooled = 0; }
    void Commit() {
        if (pooled <= 0) return;
        commit_amount = pooled;
        Earn(pooled, true);
        Discard();
        ++commit_serial;
    }
};
}  // namespace Currency
