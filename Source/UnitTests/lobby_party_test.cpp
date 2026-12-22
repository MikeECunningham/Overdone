// SPDX-License-Identifier: Apache-2.0
#include <Online/lobby_party.h>
#include <tut/tut.hpp>

namespace tut {
struct lobby_party_data {
    LobbyParty party;
    Json::Value room;

    lobby_party_data() {
        room["waiting"] = true;
        room["slot_definitions"]["ready_check"] = true;
        room["decision_host"] = 255;
        party.ReadOptions(room["slot_definitions"]);
        add(255, 255);
        add(1, 1);
        add(256, 1);
        party.Refresh(room);
    }
    void add(int id, int peer) {
        Json::Value player;
        player["id"] = id;
        player["peer"] = peer;
        player["connected"] = true;
        player["bot"] = false;
        room["players"].append(player);
    }
};
typedef test_group<lobby_party_data> lobby_party_group;
lobby_party_group lobby_party_tests("LobbyParty");
typedef lobby_party_group::object lobby_party_test;

template <>
template <>
void lobby_party_test::test<1>() {
    const auto now = std::chrono::steady_clock::now();
    const unsigned revision = party.revision;
    ensure(!party.CanStart(now));
    ensure(!party.Vote(2, true, revision, now));
    ensure(party.Vote(1, true, revision, now));
    ensure(!party.Vote(1, true, revision, now));
    ensure_equals(party.View(1)["ready_players"].size(), 2u);
    ensure(party.Vote(255, true, revision, now));
    ensure_equals(party.Snapshot(now)["remaining"].asInt(), 5000);
    ensure(!party.CanStart(now + std::chrono::milliseconds(4999)));
    ensure(party.CanStart(now + std::chrono::seconds(5)));
    ensure(party.Vote(1, false, revision, now));
    ensure(!party.CanStart(now + std::chrono::seconds(6)));
    room["players"][1]["name"] = "Kit";
    party.Refresh(room);
    ensure(party.Ready(255));
    room["players"][1]["team"] = 2;
    party.Refresh(room);
    ensure(!party.Ready(255));
    ensure(!party.Vote(1, true, revision, now));
}

template <>
template <>
void lobby_party_test::test<2>() {
    party.WatchSeat(1, LobbyParty::Watch);
    party.WatchSeat(256, LobbyParty::NextRound);
    party.Refresh(room);
    ensure(party.CanStart());
    ensure(!party.Voting());
    room["party"] = party.Snapshot();
    LobbyParty remote;
    remote.Receive(room);
    ensure_equals(remote.watchers.at(256), int(LobbyParty::NextRound));
    remote.Move(1, 256);
    ensure_equals(remote.watchers.at(1), int(LobbyParty::NextRound));
    remote.WatchSeat(256, LobbyParty::Immediately);
    remote.Refresh(room);
    ensure(remote.Voting());
    room["players"].clear();
    remote.Refresh(room, true);
    ensure(remote.Watching(1));
    remote.Refresh(room);
    ensure(!remote.Watching(1));
}

template <>
template <>
void lobby_party_test::test<3>() {
    room["party"] = party.Snapshot();
    room["party"]["ready"].append(400);
    room["party"]["watching"].append(255);
    room["party"]["watching"].append(42);
    room["party"]["next"].append(1);
    room["party"]["remaining"] = 0;
    party.Receive(room);
    ensure(!party.CanStart());
    ensure(party.watchers.empty());
}
}  // namespace tut
