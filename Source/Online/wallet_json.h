// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <Online/wallet.h>
#include <JSON/json.h>

namespace Currency {
inline Json::Value WriteWallet(const Wallet& w) {
    Json::Value j;
    j["held"] = w.held;
    j["pooled"] = w.pooled;
    j["serial"] = w.commit_serial;
    j["amount"] = w.commit_amount;
    return j;
}

inline bool ReadWallet(const Json::Value& j, Wallet& w) {
    if (!j.isObject() || !j["held"].isNumeric() || !j["pooled"].isNumeric() ||
        !j["amount"].isNumeric() || !j["serial"].isUInt()) return false;
    Wallet candidate;
    candidate.held = j["held"].asDouble();
    candidate.pooled = j["pooled"].asDouble();
    candidate.commit_amount = j["amount"].asDouble();
    candidate.commit_serial = j["serial"].asUInt();
    if (!Wallet::Valid(candidate.held) || !Wallet::Valid(candidate.pooled) ||
        !Wallet::Valid(candidate.commit_amount)) return false;
    w = candidate;
    return true;
}

inline bool ValidKey(const std::string& key) {
    return !key.empty() && key.size() <= 64 &&
           key.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_.:") == std::string::npos;
}

inline bool ValidBook(const Json::Value& book) {
    if (!book.isObject()) return false;
    for (const auto& currency : book.getMemberNames()) {
        const auto& accounts = book[currency];
        if (!ValidKey(currency) || !accounts.isObject()) return false;
        for (const auto& key : accounts.getMemberNames()) {
            Wallet w;
            if (!ValidKey(key) || !ReadWallet(accounts[key], w) || w.pooled > Wallet::kMaximum - w.held) return false;
        }
    }
    return true;
}
}  // namespace Currency
