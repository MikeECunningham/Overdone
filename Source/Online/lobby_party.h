// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <Online/lobby_authority.h>
#include <JSON/json.h>

#include <algorithm>
#include <chrono>
#include <map>
#include <set>

// Votes belong to connections. A spectator retains a roster identity and a
// local input device, but has no simulation seat until admitted by the host.
class LobbyParty {
    using Player = LobbyAuthority::Player;
    using Peer = LobbyAuthority::Peer;
    using Clock = std::chrono::steady_clock;
    using Time = Clock::time_point;

    std::set<Peer> parties_, ready_;
    std::map<Player, Peer> players_;
    Json::Value selection_;
    Time start_{};

    static Json::Value Selection(const Json::Value& room) {
        Json::Value key;
        for (const char* field : {"save_slot", "mode", "campaign", "map", "layout", "build", "mode_settings", "match_settings",
                                  "decision_host", "leaders", "allow_all_pause", "honour_mode", "force_teams", "host_controls_teams"})
            key[field] = room[field];
        const auto& slots = room["slot_definitions"];
        for (const char* field : {"auto_admit", "allow_latecomers", "ai_style", "ready_check", "late_join"}) key[field] = slots[field];
        for (const auto& slot : slots["slots"]) {
            if (!slot.isObject()) continue;
            auto& row = key["slots"].append(Json::Value());
            for (const char* field : {"id", "uid", "kind", "bot_ai", "bot_difficulty", "team", "team_reserved"})
                row[field] = slot[field];
        }
        for (const auto& player : room["players"]) {
            if (!player.isObject()) continue;
            auto& row = key["players"].append(Json::Value());
            for (const char* field : {"id", "peer", "local_index", "bot", "connected", "team"})
                row[field] = player[field];
        }
        return key;
    }

   public:
    enum Arrival { Immediately,
                   NextRound,
                   Watch };
    bool check = false;
    int arrivals = Immediately;
    unsigned revision = 0;
    // Only the small recap is sent to guests. Rules remain with the host.
    Json::Value recap, rematch_rules;
    std::string result;
    std::map<Player, int> watchers;

    void SaveOptions(Json::Value& slots) const {
        if (check) slots["ready_check"] = true;
        if (arrivals) slots["late_join"] = arrivals;
    }

    void ReadOptions(const Json::Value& slots) {
        check = slots["ready_check"].isBool() && slots["ready_check"].asBool();
        const auto& late = slots["late_join"];
        arrivals = late.isInt() && late.asInt() >= Immediately && late.asInt() <= Watch ? late.asInt() : Immediately;
    }

    bool Watching(Player id) const { return watchers.count(id) != 0; }
    bool Voting() const { return check && parties_.size() > 1; }
    bool Ready(Peer peer) const { return ready_.count(peer) != 0; }
    bool AllReady() const { return Voting() && ready_ == parties_; }
    bool CanStart(Time now = Clock::now()) const { return !Voting() || (AllReady() && now >= start_); }

    void ResetVotes() {
        ++revision;
        ready_.clear();
        start_ = {};
    }

    void WatchSeat(Player id, int policy) {
        if (policy == Immediately)
            watchers.erase(id);
        else
            watchers[id] = policy;
        ResetVotes();
    }

    void Move(Player from, Player to) {
        const int a = Watching(from) ? watchers.at(from) : Immediately;
        const int b = Watching(to) ? watchers.at(to) : Immediately;
        WatchSeat(from, b);
        WatchSeat(to, a);
    }

    void Refresh(const Json::Value& room, bool migrating = false) {
        std::map<Player, Peer> humans;
        std::set<Peer> peers;
        for (const auto& row : room["players"]) {
            if (!row.isObject() || !row["bot"].isBool() || row["bot"].asBool() || !row["id"].isUInt() ||
                !row["peer"].isUInt() || row["peer"].asUInt() > 255 || !row["connected"].isBool()) continue;
            const Player id = row["id"].asUInt();
            const Peer peer = static_cast<Peer>(row["peer"].asUInt());
            humans[id] = peer;
            if (!Watching(id) && row["connected"].asBool() && room["waiting"].asBool()) peers.insert(peer);
        }
        for (auto it = watchers.begin(); it != watchers.end();) {
            if (!migrating && !humans.count(it->first))
                it = watchers.erase(it);
            else
                ++it;
        }
        Json::Value selection = check && peers.size() > 1 ? Selection(room) : Json::Value();
        if (peers != parties_ || selection != selection_) ResetVotes();
        parties_.swap(peers);
        players_.swap(humans);
        selection_.swap(selection);
    }

    bool Vote(Peer peer, bool ready, unsigned generation, Time now = Clock::now()) {
        if (!Voting() || generation != revision || !parties_.count(peer) || Ready(peer) == ready) return false;
        if (ready)
            ready_.insert(peer);
        else
            ready_.erase(peer);
        start_ = AllReady() ? now + std::chrono::seconds(5) : Time{};
        return true;
    }

    Json::Value Snapshot(Time now = Clock::now()) const {
        Json::Value out;
        out["generation"] = revision;
        out["parties"] = Json::Value(Json::arrayValue);
        out["ready"] = Json::Value(Json::arrayValue);
        out["watching"] = Json::Value(Json::arrayValue);
        out["next"] = Json::Value(Json::arrayValue);
        for (auto peer : parties_) out["parties"].append(peer);
        for (auto peer : ready_) out["ready"].append(peer);
        for (const auto& entry : watchers) {
            out["watching"].append(entry.first);
            if (entry.second == NextRound) out["next"].append(entry.first);
        }
        out["remaining"] = AllReady() ? 0 : -1;
        if (AllReady() && now < start_) {
            const auto left = std::chrono::duration_cast<std::chrono::nanoseconds>(start_ - now).count();
            out["remaining"] = int((left + 999999) / 1000000);
        }
        return out;
    }

    void Receive(const Json::Value& room) {
        if (!room.isObject() || !room["waiting"].isBool() || !room["slot_definitions"].isObject() ||
            !room["players"].isArray() || !room["party"].isObject()) {
            ResetVotes();
            return;
        }
        ReadOptions(room["slot_definitions"]);
        if (room["waiting"].asBool()) recap = room["last_match"];
        const auto& data = room["party"];
        watchers.clear();
        for (const auto& id : data["watching"])
            if (id.isUInt() && id != room["decision_host"]) watchers[id.asUInt()] = Watch;
        for (const auto& id : data["next"])
            if (id.isUInt() && Watching(id.asUInt())) watchers[id.asUInt()] = NextRound;
        Refresh(room);
        ready_.clear();
        revision = data["generation"].isUInt() ? data["generation"].asUInt() : 0;
        for (const auto& peer : data["ready"]) {
            if (peer.isUInt() && peer.asUInt() <= 255 && parties_.count(static_cast<Peer>(peer.asUInt())))
                ready_.insert(static_cast<Peer>(peer.asUInt()));
        }
        int ms = data["remaining"].isInt() ? data["remaining"].asInt() : 5000;
        start_ = Clock::now() + std::chrono::milliseconds(std::max(0, std::min(ms, 5000)));
    }

    Json::Value View(Peer local) const {
        Json::Value view = Snapshot();
        view["check"] = check;
        view["arrivals"] = arrivals;
        view["voting"] = Voting();
        view["eligible"] = parties_.count(local) != 0;
        view["mine"] = Ready(local);
        view["ready_players"] = Json::Value(Json::arrayValue);
        for (const auto& entry : players_)
            if (!Watching(entry.first) && Ready(entry.second)) view["ready_players"].append(entry.first);
        return view;
    }
};
