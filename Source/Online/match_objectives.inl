// PvP objective simulation, included in MatchScore's private namespace.
// Defeat callbacks may run under the peer lock. Queue changes to the roster,
// world and role assignments here and apply them on the host update instead.
using RosterRows = std::vector<PlayerState>;
using TeamSeats = std::map<int, std::vector<int>>;

template<class T>
void Shuffle(std::vector<T>& list) {
    static std::mt19937 rng(std::random_device{}());
    std::shuffle(list.begin(), list.end(), rng);
}
bool Present(const PlayerState& p) {
    return (p.connected || p.is_bot) && Actor(p.object_id);
}
const PlayerState* Seat(const RosterRows& rows, int id) {
    for (const auto& row : rows) if (int(row.player_id) == id && Present(row)) return &row;
    return nullptr;
}
TeamSeats Teams(const RosterRows& rows) {
    TeamSeats groups;
    for (const auto& row : rows) if (Present(row)) groups[Group(row)].push_back(row.player_id);
    return groups;
}
int Pick(std::vector<int> ids, int except = -1) {
    if (ids.size() > 1) ids.erase(std::remove(ids.begin(), ids.end(), except), ids.end());
    if (ids.empty()) return -1;
    Shuffle(ids);
    return ids.front();
}
int Best(const std::map<int,int>& scores, bool tie_break = false) {
    int leader = -1, best = std::numeric_limits<int>::min();
    for (auto& row : scores) {
        if (row.second > best) { leader = row.first; best = row.second; }
        else if (!tie_break && row.second == best) leader = -1;
    }
    return leader;
}
void AddPoints(int seat, int team, int amount) {
    state.game.points[seat] += amount;
    state.round_points[team] += amount;
    if (amount) state.score_changed = true;
}
void CheckScores(const TeamSeats& teams) {
    const int scoring = Rule("scoring");
    for (auto& team : teams) {
        int& points = state.round_points[team.first];
        if (scoring == 1 || scoring == 2) {
            points = state.game.points[team.second.front()];
            for (int id : team.second) {
                int score = state.game.points[id];
                points = scoring == 1 ? std::min(points,score) : std::max(points,score);
            }
        }
    }
    const int best = Best(state.round_points);
    if (best >= 0 && Rule("limit") > 0 && state.round_points[best] >= Rule("limit")) Finish(best);
}
void WakeTeam(int team) {
    for (auto& p : Roster()) {
        if (Group(p) == team && (state.lives[p.player_id].down || state.defeated.count(p.object_id)))
            state.game.respawn_now.insert(p.player_id);
    }
}
void MoveZone() {
    auto& g = state.game;
    if (g.zones.empty()) return;
    std::vector<int> candidates;
    for (int i = 0; i < int(g.zones.size()); ++i) candidates.push_back(i);
    g.current = Rule("random_order") ? Pick(candidates, g.current) : (g.current + 1) % int(g.zones.size());
    g.entered = false;
    g.vip_at_goal.clear();
    g.move = game_timer.game_time + Rule("move_time");
}
void NewJuggernaut(int seat, bool immediate = false) {
    auto& g = state.game;
    g.jug = -1;
    g.jug_pending = seat;
    g.next_jug = game_timer.game_time + (immediate ? 0 : Rule("next_delay"));
}
void ScoreDefeat(const PlayerState& victim, const PlayerState* killer, bool enemy,
                 const std::set<PlayerID>& assists, int kind) {
    auto& g = state.game;
    const int v = victim.player_id, team = Group(victim);
    const int k = killer ? int(killer->player_id) : -1;
    const int attacker_team = killer ? Group(*killer) : -1;
    const bool betrayal = killer && !enemy && k != v;
    const bool kill = killer && enemy;
    auto roster = Roster();
    auto teams = Teams(roster);
    const bool vip_death = g.vip.count(team) && g.vip[team] == v;
    const bool victim_jug = v == g.jug;
    const int leader = Best(g.points);
    g.streaks[v] = 0;
    if (betrayal) {
        g.penalties[k] += Rule("betrayal_delay");
        if (!killer->is_bot) g.betrayals.push_back(killer->object_id);
        AddPoints(k, attacker_team, Rule("betrayal") + (vip_death ? Rule("vip_betrayal") : 0));
    } else if (!kill) {
        g.penalties[v] += Rule("suicide_delay");
        AddPoints(v, team, Rule("suicide"));
    } else {
        const int spree = ++g.streaks[k];
        int points = Rule("kill");
        if (Net()->IsDeathmatch()) {
            if (leader == v) points += Rule("leader_kill");
            if (kind == 2 || kind == 4) points += Rule("weapon_kill");
            if (kind == 1) points += Rule("melee_kill");
            if (kind == 3) points += Rule("assassination_kill");
            if (kind == 4) points += Rule("throw_kill");
            if (kind == 5) points += Rule("fall_kill");
            if (spree % 5 == 0) points += Rule("spree");
            if (Lives() && std::all_of(teams[team].begin(), teams[team].end(), [](int id) {
                    return state.round_deaths[id] >= Lives();
                })) points += Rule("elimination");
        } else if (Mode("blade")) {
            if (g.carriers.count(k)) points += Rule("carrier_kill");
            if (g.carriers.count(v)) points += Rule("takedown");
        } else if (Mode("juggernaut")) {
            if (k == g.jug) points += Rule("carrier_kill");
            if (victim_jug) points += Rule("takedown");
        } else if (Mode("infection")) {
            bool symmetric = Rule("symmetric");
            points = Rule(!symmetric && attacker_team == 2 ? "zombie_kill" : "human_kill");
            // Several deaths can arrive before the host commits the batch of
            // team changes. Count pending departures before converting a last survivor.
            bool protect = symmetric && Rule("last.convertible") == 0 &&
                std::none_of(teams[team].begin(),teams[team].end(),[&](int id) {
                    return id != v && !g.conversions.count(id);
                });
            if (!protect && PvPRules::Trait(killer->object_id, "convert") && PvPRules::Trait(victim.object_id, "convertible")) {
                g.conversions[v] = attacker_team;
                if (g.first_infected < 0) g.first_infected = v;
            }
        } else if (Mode("vip")) {
            if (vip_death) points += Rule("takedown");
            if (g.vip.count(attacker_team) && g.vip[attacker_team] == k) points += Rule("carrier_kill");
        }
        AddPoints(k, attacker_team, points);
        if (Rule("respawn_kill")) WakeTeam(attacker_team);
    }
    for (int id : assists) if (auto* seat = Seat(roster,id)) AddPoints(id, Group(*seat), Rule("assist"));
    if (Mode("juggernaut")) {
        if (victim_jug) {
            if (Rule("revive")) {
                state.round_deaths.clear();
                for (const auto& p : roster) if (state.lives[p.player_id].down) g.respawn_now.insert(p.player_id);
            }
            int next = Rule("next");
            if (next == 0 && kill) NewJuggernaut(k);
            else if (next == 1 || next == 2) NewJuggernaut(v);
            else {
                std::vector<int> choices;
                for (const auto& p : roster) if (Present(p)) choices.push_back(p.player_id);
                NewJuggernaut(Pick(choices,v));
            }
        } else if (g.jug < 0 && g.jug_pending < 0) {
            if (Rule("first") == 1 && kill) NewJuggernaut(k,true);
            if (Rule("first") == 2) NewJuggernaut(v,true);
        } else if (kill && g.jug == k && Rule("next") == 1) NewJuggernaut(v,true);
    }
    if (vip_death) {
        AddPoints(v, team, Rule("vip_death"));
        if (Rule("end_on_death")) {
            if (kill) Finish(attacker_team);
            else {
                auto rivals = state.round_points;
                rivals.erase(team);
                Finish(Best(rivals));
            }
        }
        if (Rule("next") != 1) {
            g.vip.erase(team);
            if (Rule("next") == 0) g.vip_wait[team] = v;
            else g.vip[team] = Pick(teams[team], v);
            if (Rule("move_time") == -2) g.moving = true;
        }
    } else if (g.vip_wait.count(team)) {
        g.vip_wait.erase(team);
        g.vip[team] = v;
        if (Rule("move_time") == -2) g.moving = true;
    }
    if (!Net()->IsCTF()) CheckScores(teams);
}
void CommitTeams(const RosterRows& rows) {
    auto& g = state.game;
    if (g.conversions.empty()) return;
    std::vector<std::pair<ObjectID,int>> assignments;
    for (const auto& p : rows) if (Present(p)) {
        auto it = g.conversions.find(p.player_id);
        assignments.emplace_back(p.object_id, it == g.conversions.end() ? Group(p) : it->second);
    }
    if (Net()->AssignModeTeams(assignments)) g.conversions.clear();
}
void SetUpTeams(const RosterRows& rows) {
    auto& g = state.game;
    std::vector<std::pair<ObjectID,int>> assignments;
    if (Mode("juggernaut") && Rule("allies")) {
        bool changed = false;
        for (const auto& p : rows) if (Present(p)) {
            // There is no alliance yet when the first kill selects the title.
            int team = g.jug < 0 ? int(p.player_id) + 1 : int(p.player_id) == g.jug ? 2 : 1;
            changed |= Net()->AssignedModeTeam(p.object_id) != team;
            assignments.emplace_back(p.object_id,team);
        }
        if (changed) Net()->AssignModeTeams(assignments);
        return;
    }
    if (Net()->IsFreeForAll()) return;
    bool changed = false;
    const bool outbreak = Mode("infection") && !Rule("symmetric");
    if (outbreak && !state.teams_ready && !state.saved_elapsed) {
        std::vector<int> seats;
        for (const auto& p : rows) if (Present(p)) seats.push_back(p.player_id);
        Shuffle(seats);
        int n = Rule("zombies");
        if (n < 0) n = (-n * int(seats.size()) + 99) / 100;
        n = std::min(int(seats.size()) - 1, std::max(1, n));
        for (int id : state.next_alpha) if (int(g.alphas.size()) < n && Seat(rows,id)) g.alphas.insert(id);
        for (int id : seats) if (int(g.alphas.size()) < n) g.alphas.insert(id);
        for (const auto& p : rows) if (Present(p))
            assignments.emplace_back(p.object_id,g.alphas.count(p.player_id) ? 2 : 1);
        Net()->AssignModeTeams(assignments);
        return;
    }
    const int selected = Rule("teams");
    const int count = selected < 2 ? 2 : std::min(8, selected);
    std::vector<int> population(count);
    RosterRows unassigned;
    for (const auto& p : rows) {
        if (!Present(p)) continue;
        int team = Net()->AssignedModeTeam(p.object_id);
        if (!state.teams_ready && !state.saved_elapsed && (selected >= 2 || Mode("infection"))) team = 0;
        const auto* slot = Net()->GetLobbySlot(p.player_id);
        if (!team && selected < 2 && slot && slot->team_reserved && !outbreak) { team = p.team; changed = true; }
        if (!team) unassigned.push_back(p);
        else {
            assignments.emplace_back(p.object_id, team);
            if (team <= count) ++population[team - 1];
        }
    }
    std::sort(unassigned.begin(), unassigned.end(), [](const PlayerState& a, const PlayerState& b) {
        if (Net()->IsLobbyHost(a.player_id) != Net()->IsLobbyHost(b.player_id)) return Net()->IsLobbyHost(a.player_id);
        return std::tie(a.is_bot, a.local_index, a.player_id) < std::tie(b.is_bot, b.local_index, b.player_id);
    });
    for (const auto& seat : unassigned) {
        int index = std::min_element(population.begin(),population.end()) - population.begin();
        if (outbreak) index = population[1] == 0 ? 1 : 0;
        ++population[index];
        assignments.emplace_back(seat.object_id, index + 1);
    }
    if (changed || !unassigned.empty()) Net()->AssignModeTeams(assignments);
}

// Anchor the layout to the playable area, not the campaign entry point. CTF
// and the PVP Weapons variant use this same connected perimeter. Project the
// interior positions down onto terrain and validate the route in both directions.
class ObjectiveSites {
    SceneGraph* graph;
    NavMesh* nav;
    NavPoint start;
    vec3 origin, mid, extent;
    std::vector<vec3> samples;
    bool Reachable(vec3 point, vec3& ground) {
        vec3 standing;
        if (!Net()->FindSafeSpot(point + vec3(0,.9f,0),vec3(0,0,1),0,&standing) ||
            !graph->bullet_world_->CheckRayCollision(standing, standing - vec3(0,2,0), &ground)) return false;
        if (!start.IsSuccess()) return true;
        auto dest = nav->GetNavPoint(ground);
        if (!dest.IsSuccess() || distance_squared(dest.GetPoint(),ground) > 3.f) return false;
        auto route = [&](vec3 from, vec3 to) {
            auto path = nav->FindPath(from,to,0xffff,0);
            return path.success && !path.waypoints.empty() && distance_squared(path.waypoints.back(),to) < 4.f;
        };
        return route(start.GetPoint(),dest.GetPoint()) && route(dest.GetPoint(),start.GetPoint());
    }
    void Project(vec3 p, float height) {
        vec3 ground;
        if (graph->bullet_world_->CheckRayCollision(p + vec3(0,height,0),p - vec3(0,height,0),&ground))
            samples.push_back(ground);
    }
   public:
    ObjectiveSites(SceneGraph* scene, vec3 entry) : graph(scene), nav(scene->GetNavMesh()), origin(entry) {
        if (nav) start = nav->GetNavPoint(entry);
        auto edge = CompetitiveSpawn::Perimeter(graph,entry,mid,extent);
        if (edge.empty()) {
            // For maps without navigation, sample several radial bands so a
            // failed distant probe can fall back to a closer, safer landing.
            mid = entry;
            extent = vec3(100.f, 0.f, 100.f);
            for (int i = 0; i < 32; ++i) {
                float angle = i * 6.2831853f / 32;
                vec3 axis(std::cos(angle),0,std::sin(angle));
                for (float radius : {90.f,64.f,40.f,24.f,12.f,6.f})
                    Project(entry + radius * axis,std::min(24.f,radius));
            }
        } else {
            for (auto p : edge) {
                samples.push_back(p);
                for (float t : {.75f,.50f,.25f,.1f})
                    Project(mid+(p-mid)*t,extent.y()+4.f);
            }
            Project(mid,extent.y()+4.f);
        }
        Project(entry,4.f);
    }
    std::vector<Zone> Locations(int count, bool center, bool bases, const std::vector<Zone>& keep_clear = {}) {
        std::vector<Zone> points;
        if (!Mode("assault") ? center : bases) for (auto* marker : graph->GetObjectsOfType(_hotspot_object)) {
            auto* params = marker->GetScriptParams();
            if (!marker->enabled_ || !params->HasParam("PvP zone radius")) continue;
            Zone zone;
            zone.pos = marker->GetTranslation();
            zone.owner = params->ASGetInt("Team");
            zone.radius = std::min(20.f, std::max(.5f,params->ASGetFloat("PvP zone radius")));
            points.push_back(zone);
            if (points.size() >= 32) break;
        }
        if (!points.empty() && !Mode("assault")) return points;
        auto clearance = [&](vec3 p) {
            float nearest = 1e9f;
            for (const auto& zone : points) nearest = std::min(nearest, CompetitiveSpawn::HorizontalDistance(p, zone.pos));
            for (const auto& zone : keep_clear) nearest = std::min(nearest, CompetitiveSpawn::HorizontalDistance(p, zone.pos));
            return nearest;
        };
        // Lay the two approaches perpendicular to the line of control points.
        // Offset staging locations between hills on a four-hill circuit.
        float bearing = extent.x() >= extent.z() ? 0.f : 1.5707963f;
        if (bases && keep_clear.size() >= 3) bearing += keep_clear.size() == 3 ? 1.5707963f : .7853982f;
        for (int n = center ? -1 : 0; n < count; ++n) {
            const float angle = bearing + std::max(0,n) * 6.2831853f / std::max(1,count);
            const float scale = n < 0 ? 0.f : bases ? .86f : .63f;
            const vec3 target = mid + vec3(extent.x()*std::cos(angle),0,extent.z()*std::sin(angle)) * scale;
            std::vector<std::pair<float, size_t>> ranked;
            for (size_t i = 0; i < samples.size(); ++i) {
                const auto& p = samples[i];
                float separation = clearance(p);
                float cost = CompetitiveSpawn::HorizontalDistance(p,target) + 3.f * std::max(0.f, 16.f-separation);
                ranked.emplace_back(cost,i);
            }
            std::sort(ranked.begin(),ranked.end());
            for (const auto& pick : ranked) {
                vec3 ground;
                if (!Reachable(samples[pick.second],ground) || clearance(ground) < 8.f) continue;
                points.push_back({ground});
                break;
            }
        }
        if (points.empty() && center) points.push_back({origin});
        return points;
    }
};
const char* const kBladePath = "Data/Items/heavenly_blade.xml";
ItemObject* BladeItem(SceneGraph* graph, int id) {
    auto* object = id >= 0 && graph->DoesObjectWithIdExist(id) ? graph->GetObjectFromID(id) : nullptr;
    return object && object->GetType() == _item_object && object->obj_file == kBladePath ?
           static_cast<ItemObject*>(object) : nullptr;
}
void RemoveBlade(SceneGraph* graph, Blade& blade) {
    auto* item = BladeItem(graph,blade.id);
    if (item) {
        if (auto* holder = Actor(item->HeldByWhom())) {
            holder->NetworkDetachItem(blade.id);
            holder->Execute("NotifyItemDetach(" + std::to_string(blade.id) + ");");
            item->SetParent(nullptr);
            Net()->Send<OnlineMessages::AttachToMessage>(holder->GetID(), blade.id, 0, false, false, nullptr, vec3(1), 0, true);
        }
        graph->map_editor->DeleteID(blade.id);
    }
    blade.id = -1;
    blade.carrier = -1;
}
void SpawnBlade(SceneGraph* graph, Blade& blade, const vec3& point) {
    RemoveBlade(graph,blade);
    blade.pos = point + vec3(0,.7f,0);
    blade.target = blade.planted_by = -1;
    blade.timer = blade.arming = blade.disarming = 0;
    blade.planted = false;
    blade.moved = distance_squared(blade.home,point) > 4;
    int id = graph->map_editor->CreateObject(kBladePath);
    auto* item = BladeItem(graph,id);
    if (!item) return;
    blade.id = id;
    item->exclude_from_save = item->exclude_from_undo = true;
    item->SetState(ItemObject::kFree);
    item->SetTranslation(blade.pos);
    item->SetPosition(blade.pos);
    item->ActivatePhysics();
    Net()->Send<OnlineMessages::CreateEntity>(kBladePath, blade.pos, id);
}
void StartObjectives(SceneGraph* graph, const RosterRows& rows, float now) {
    auto& g = state.game;
    auto teams = Teams(rows);
    if (teams.empty()) return;
    const bool restored = state.saved_elapsed > 0;
    g.started = now - state.saved_elapsed;
    state.saved_elapsed = 0;
    g.last = now;
    g.tick = now + 1;
    g.move = now + (restored ? g.move : Rule("move_time"));
    for (const auto& team : teams) {
        state.round_points.emplace(team.first,0);
        for (int seat : team.second) g.points.emplace(seat,0);
    }
    auto defender = teams.begin();
    std::advance(defender, (state.round-1) % teams.size());
    g.defender = defender->first;
    if (Mode("juggernaut") && !Rule("first") && g.jug < 0) {
        std::vector<int> seats;
        for (const auto& row : rows) if (Present(row)) seats.push_back(row.player_id);
        g.jug = Pick(seats);
    }
    if (Net()->IsDeathmatch() || Net()->IsCTF() || Mode("infection") ||
        ((Mode("vip") || Mode("juggernaut")) && !Rule("goals"))) return;
    auto* first = Actor(Seat(rows,teams.begin()->second.front())->object_id);
    vec3 origin = first->position;
    ObjectiveSites sites(graph,origin);
    if (restored && (!g.zones.empty() || !g.blades.empty())) {
        // Keep the original objective layout even if the roster moved.
    } else if (Mode("assault")) {
        int count = int(teams.size());
        auto spots = sites.Locations(count,false,true);
        // Reserve explicit team markers first, then distribute remaining bases
        // across the perimeter. Also gives attackers a spawn in one-sided play.
        for (auto& team : teams) {
            auto iter = std::find_if(spots.begin(),spots.end(),[&](const Zone& zone) { return zone.owner == team.first; });
            if (iter == spots.end()) iter = std::find_if(spots.begin(),spots.end(),[](const Zone& z) { return !z.owner; });
            Zone zone;
            if (iter != spots.end()) { zone = *iter; spots.erase(iter); }
            else zone.pos = Actor(Seat(rows,team.second.front())->object_id)->position - vec3(0,.8f,0);
            zone.owner = team.first;
            state.bases.push_back({zone.owner,zone.pos,9});
            if (Rule("bomb_mode") != 1 || team.first == g.defender) g.zones.push_back(zone);
            if (!Rule("bomb_mode") || (Rule("bomb_mode") == 1 && team.first != g.defender)) {
                Blade blade;
                blade.home = zone.pos;
                blade.team = team.first;
                g.blades.push_back(blade);
            }
        }
        if (Rule("bomb_mode") == 2) {
            Blade neutral;
            neutral.home = sites.Locations(0,true,false).front().pos;
            g.blades.push_back(neutral);
        }
    } else if (Mode("blade")) {
        Blade neutral;
        neutral.home = sites.Locations(0,true,false).front().pos;
        g.blades.push_back(neutral);
    } else if (Mode("territories") || Mode("hill") || Rule("goals")) {
        g.zones = sites.Locations(Mode("territories") ? 2 : 4,true,false);
        for (auto& zone : g.zones) {
            if (Mode("territories") && Rule("asymmetric")) zone.owner = g.defender;
            else if (!Mode("territories")) zone.owner = 0;
        }
        if (Rule("random_order")) MoveZone();
    }
    // Without staging points the first seat starts on top of the neutral
    // objective. Survey opposing approaches for the opening deployment only.
    if (!restored && !Mode("assault") && teams.size() > 1 && teams.size() <= 12) {
        auto avoid = g.zones;
        if (Mode("blade")) avoid.push_back({g.blades.front().home});
        auto positions = sites.Locations(int(teams.size()),false,true,avoid);
        if (positions.size() == teams.size()) {
            size_t index = 0;
            for (const auto& team : teams) state.bases.push_back({team.first,positions[index++].pos,3.f});
        }
    }
    std::set<int> claimed;
    for (auto& blade : g.blades) {
        if (blade.planted) continue;
        // An inventory restored from a game save already has the held blade.
        for (auto* item : graph->GetObjectsOfType(_item_object)) {
            if (item->obj_file != kBladePath || claimed.count(item->GetID())) continue;
            blade.id = item->GetID();
            claimed.insert(blade.id);
            break;
        }
        if (blade.id < 0) {
            if (restored && blade.moved) {
                float elapsed = blade.timer;
                SpawnBlade(graph,blade,blade.pos - vec3(0,.7f,0));
                blade.timer = elapsed;
            } else SpawnBlade(graph,blade,blade.home);
        }
        claimed.insert(blade.id);
    }
}
void EndObjectives(SceneGraph* graph, const RosterRows& rows) {
    auto& g = state.game;
    state.next_alpha.clear();
    if (Mode("infection")) {
        if (Rule("next") == 0) state.next_alpha.push_back(Best(g.points,true));
        if (Rule("next") == 1) state.next_alpha.push_back(g.first_infected);
        if (Rule("next") == 2) state.next_alpha.assign(g.alphas.begin(),g.alphas.end());
    }
    for (auto& blade : g.blades) RemoveBlade(graph,blade);
    for (const auto& p : rows) if (Present(p)) PvPRules::SetRoles(p.object_id,"");
    g = Objectives{};
    state.objective.clear();
}
void Marker(const vec3& p, const std::string& caption, int team = 0, float radius = 0, float amount = 0,
            int shape = 0, int follow = -1, int claimant = 0) {
    Json::Value row(Json::arrayValue);
    row.append(p.x()); row.append(p.y()); row.append(p.z());
    row.append(caption); row.append(team); row.append(radius); row.append(amount); row.append(shape);
    if (follow >= 0 || claimant) row.append(follow);
    if (claimant) row.append(claimant);
    state.game.markers.append(row);
}
bool InZone(const PlayerState& player, const Zone& zone) {
    if (!CompetitiveSeatAlive(player.player_id)) return false;
    auto pos = Actor(player.object_id)->position;
    return std::abs(pos.y() - zone.pos.y()) < 2.8f && CompetitiveSpawn::HorizontalDistance(pos,zone.pos) <= zone.radius;
}
TeamSeats Occupants(const RosterRows& rows, const Zone& zone) {
    TeamSeats groups;
    for (const auto& p : rows) if (Present(p) && InZone(p,zone)) groups[Group(p)].push_back(p.player_id);
    return groups;
}
void Role(const PlayerState& seat, const std::string& roles) {
    PvPRules::SetRoles(seat.object_id,roles);
}
void OrderBot(const PlayerState& seat, vec3 dest, bool rush = false) {
    if (!seat.is_bot || !CompetitiveSeatAlive(seat.player_id)) return;
    auto* a = Actor(seat.object_id);
    if (!a || !a->ASHasVar("ctf_has_goal")) return;
    a->ASSetBoolVar("ctf_has_goal",true);
    a->ASSetFloatVar("ctf_goal_x",dest.x());
    a->ASSetFloatVar("ctf_goal_y",dest.y());
    a->ASSetFloatVar("ctf_goal_z",dest.z());
    if (a->ASHasVar("pvp_prioritize_goal")) a->ASSetBoolVar("pvp_prioritize_goal",rush);
}
void Hill(const RosterRows& rows, bool tick) {
    auto& g = state.game;
    const Zone& hill = g.zones[g.current];
    auto inside = Occupants(rows,hill);
    bool control = Rule("scoring") == 3 && !Net()->IsFreeForAll();
    for (const auto& p : rows) {
        if (!Present(p)) continue;
        bool in = InZone(p,hill);
        Role(p, in ? "hill" : "");
        if (!in) OrderBot(p,hill.pos);
        if (!tick || !CompetitiveSeatAlive(p.player_id)) continue;
        if (!in) AddPoints(p.player_id,Group(p),Rule("off_hill"));
        else if (!control) AddPoints(p.player_id,Group(p),Rule("hill_points") + (inside.size() == 1 ? Rule("uncontested") : 0));
    }
    if (tick && control) for (const auto& pair : inside) {
        auto& seats = pair.second;
        int id = seats[g.control[pair.first]++ % seats.size()];
        AddPoints(id,pair.first,Rule("hill_points") + (inside.size() == 1 ? Rule("uncontested") : 0));
    }
    Marker(hill.pos, inside.size() > 1 ? "Contested" : "Hill", inside.size() == 1 ? inside.begin()->first : 0, hill.radius);
}
void Territories(const RosterRows& rows, float dt, bool tick) {
    auto& g = state.game;
    int locked = 0;
    bool changed = false;
    const bool was_claiming = g.pressures;
    g.pressures = false;
    std::set<int> attackers,defenders;
    for (auto& area : g.zones) {
        auto inside = Occupants(rows,area);
        if (!area.locked && inside.size() == 1 && inside.begin()->first != area.owner) {
            int attacker = inside.begin()->first;
            if (area.claimant != attacker) { area.progress = 0; area.claimant = attacker; }
            int duration = Rule("capture_time");
            area.progress += duration > 0 ? dt/duration : 1.f;
            g.pressures = true;
            if (area.progress >= 1.f) {
                area.owner = attacker;
                changed = true;
                area.progress = 0;
                area.locked = Rule("lock");
                if (!Rule("hold_points")) AddPoints(inside.begin()->second.front(),attacker,1);
            }
        } else if (inside.size() <= 1) area.progress = 0;
        else if (!area.locked) g.pressures = true;
        if (area.locked) ++locked;
        for (const auto& team : inside) {
            auto& tag = area.owner == team.first ? defenders : attackers;
            tag.insert(team.second.begin(),team.second.end());
        }
        if (tick && area.owner && Rule("hold_points")) {
            state.round_points[area.owner] += Rule("hold_points");
            changed = true;
        }
        // The claimant and current owner differ during a takeover. Keep both
        // on the wire so the HUD can show who is advancing and who still scores.
        Marker(area.pos,area.locked ? "Secured" : inside.size() > 1 ? "Contested" : area.progress > 0 ? "Capturing" : "Territory",
               area.owner,area.radius,area.progress,0,-1,area.progress > 0 ? area.claimant : 0);
    }
    // Replicate short claims at the objective update rate, including cancellation.
    if (changed || g.pressures || was_claiming) state.score_changed = true;
    if (locked == int(g.zones.size())) Finish(Best(state.round_points));
    for (auto& p : rows) if (Present(p)) {
        if (Rule("asymmetric")) Role(p,Group(p) == g.defender ? "defender" : "attacker");
        else Role(p,defenders.count(p.player_id) ? "defender" : attackers.count(p.player_id) ? "attacker" : "");
        if (!p.is_bot) continue;
        float best = 1e15f;
        const Zone* goal = nullptr;
        for (const auto& z : g.zones) {
            if (z.locked) continue;
            // Do not strand bots defending their first capture on large maps.
            // Prefer a claimable zone regardless of the distance to it.
            const bool defend = z.owner == Group(p);
            const float cost = distance_squared(z.pos,Actor(p.object_id)->position);
            if (!goal || (defend == (goal->owner == Group(p)) ? cost < best : !defend)) {
                best = cost;
                goal = &z;
            }
        }
        if (goal) OrderBot(p,goal->pos);
    }
}
void Infection(const RosterRows& rows, const TeamSeats& teams) {
    auto& g = state.game;
    const bool symmetric = Rule("symmetric");
    for (auto& team : teams) {
        bool zombie = !symmetric && team.first == 2;
        bool last = team.second.size() == 1 && (symmetric || !zombie);
        for (int seat : team.second) {
            const auto* p = Seat(rows,seat);
            std::string role = zombie ? (g.alphas.count(seat) ? "zombie,alpha" : "zombie") : "";
            if (last) {
                role += role.empty() ? "last" : ",last";
                if (teams.size() > 1 && g.last_bonus.insert(seat).second) AddPoints(seat,team.first,Rule("last_bonus"));
            }
            Role(*p,role);
        }
    }
    if (teams.size() == 1 && teams.begin()->second.size() > 1 && (Rule("conversion_win") || !symmetric))
        Finish(teams.begin()->first);
}
void Juggernaut(const RosterRows& rows, float now) {
    auto& g = state.game;
    if (g.jug_pending >= 0 && now >= g.next_jug) {
        g.jug = g.jug_pending;
        g.jug_pending = -1;
        if (Rule("move_time") == -2) MoveZone();
    }
    if (g.jug >= 0 && !Seat(rows,g.jug)) {
        std::vector<int> choices;
        for (auto& p : rows) if (Present(p)) choices.push_back(p.player_id);
        g.jug = Pick(choices);
    }
    auto* jug = Seat(rows,g.jug);
    bool goals = Rule("goals") && !g.zones.empty();
    if (goals) {
        Zone& zone = g.zones[g.current];
        Marker(zone.pos, "Destination",0,zone.radius);
        bool at = jug && InZone(*jug,zone);
        if (at && !g.entered) {
            AddPoints(g.jug,Group(*jug),Rule("arrival"));
            if (Rule("move_time") == -1) MoveZone();
        }
        g.entered = at;
    }
    if (jug && CompetitiveSeatAlive(g.jug)) Marker(Actor(jug->object_id)->position + vec3(0,1,0),PvPRules::Title("juggernaut"),g.jug,0,0,0,g.jug);
    for (auto& p : rows) if (Present(p)) {
        bool special = g.jug == int(p.player_id);
        Role(p,special ? "juggernaut" : "");
        if (!special && jug) OrderBot(p,Actor(jug->object_id)->position);
        if (special && goals) OrderBot(p,g.zones[g.current].pos);
    }
}
void Vip(const RosterRows& rows,const TeamSeats& teams) {
    auto& g = state.game;
    const bool goals = Rule("goals") && !g.zones.empty();
    if (goals) Marker(g.zones[g.current].pos,"Destination",0,g.zones[g.current].radius);
    std::set<int> arrived;
    bool advance = false;
    for (auto& team : teams) {
        if (Rule("asymmetric") && team.first != g.defender) continue;
        auto& ids = team.second;
        if (g.vip_wait.count(team.first) && ids.size() > 1) continue;
        if (!g.vip.count(team.first) || std::find(ids.begin(),ids.end(),g.vip[team.first]) == ids.end())
            g.vip[team.first] = Pick(ids);
        auto* vip = Seat(rows,g.vip[team.first]);
        if (!vip || !CompetitiveSeatAlive(vip->player_id)) continue;
        Marker(Actor(vip->object_id)->position + vec3(0,1,0),"VIP",team.first,0,0,0,vip->player_id);
        if (goals && InZone(*vip,g.zones[g.current])) {
            if (!g.vip_at_goal.count(vip->player_id)) {
                AddPoints(vip->player_id,team.first,Rule("arrival"));
                advance = true;
            }
            arrived.insert(vip->player_id);
        }
    }
    g.vip_at_goal.swap(arrived);
    if (advance && Rule("move_time") == -1 && g.zones.size() > 1) MoveZone();
    for (auto& p : rows) if (Present(p)) {
        int team = Group(p);
        bool own = g.vip.count(team) && g.vip[team] == int(p.player_id);
        bool protect = g.vip.count(team);
        const auto* vip = protect ? Seat(rows,g.vip[team]) : nullptr;
        std::string roles = protect ? "vip_team" : "";
        if (own) roles += ",vip";
        else if (vip && CompetitiveSeatAlive(vip->player_id) && Rule("influence") > 0 &&
                 distance(Actor(p.object_id)->position,Actor(vip->object_id)->position) <= Rule("influence"))
            roles += ",proximity";
        Role(p,roles);
        if (own && goals) OrderBot(p,g.zones[g.current].pos);
        else if (!own && vip && (p.player_id % 2 || Rule("asymmetric"))) OrderBot(p,Actor(vip->object_id)->position);
        else for (auto& rival : g.vip) {
            auto* target = Seat(rows,rival.second);
            if (rival.first != team && target) { OrderBot(p,Actor(target->object_id)->position); break; }
        }
    }
}
// Pickup and drop use the game's normal item ownership protocol. Only the
// host advances an arm/disarm timer, accepts a carrier or removes the item.
void AdvanceBlade(SceneGraph* graph, Blade& b, const RosterRows& rows, float dt, bool tick) {
    auto& g = state.game;
    if (b.planted) {
        Zone& area = g.zones[b.target];
        auto inside = Occupants(rows,area);
        g.pressures = true;
        b.timer -= dt;
        bool disarming = inside.count(area.owner) && inside.size() == 1;
        b.disarming = disarming ? b.disarming + dt : 0;
        if (disarming && b.disarming >= Rule("disarm_time")) {
            if (Rule("bomb_mode") == 2) b.team = 0;
            SpawnBlade(graph,b,Rule("reset_disarm") ? b.home : area.pos);
            return;
        }
        if (b.timer <= 0) {
            AddPoints(b.planted_by,b.team,1);
            state.feed.emplace_back(game_timer.wall_time,GroupName(b.team) + " detonated the blade");
            if (state.feed.size() > 4) state.feed.pop_front();
            if (Rule("bomb_mode") == 2) b.team = 0;
            SpawnBlade(graph,b,b.home);
            return;
        }
        Marker(area.pos,"Detonation " + std::to_string(int(std::ceil(b.timer))),b.team,area.radius,
               disarming ? b.disarming/std::max(1,Rule("disarm_time")) : b.timer/std::max(1,Rule("fuse")),2);
        return;
    }
    auto* item = BladeItem(graph,b.id);
    if (!item) { SpawnBlade(graph,b,b.home); return; }
    b.pos = item->GetPhysicsPosition();
    PlayerState holder;
    bool held = FindSeat(item->HeldByWhom(),holder) && CompetitiveSeatAlive(holder.player_id) && item->state() != ItemObject::kSheathed;
    if (!held) {
        b.arming = 0;
        b.target = b.carrier = -1;
        if (distance_squared(b.home,b.pos) > 4.f) b.moved = true;
        if (b.moved) b.timer += dt;
        int reset = Mode("blade") ? 25 : Rule("reset_time");
        if (b.pos.y() < b.home.y() - 35 || (b.moved && b.timer >= reset && reset >= 0)) SpawnBlade(graph,b,b.home);
        Marker(b.pos+vec3(0,.5f,0),Mode("blade") ? "Heavenly Blade" : "Take blade", b.team);
        return;
    }
    b.pos = Actor(holder.object_id)->position;
    b.timer = 0;
    b.moved = true;
    if (b.carrier != int(holder.player_id)) { b.arming = 0; b.target = -1; }
    b.carrier = holder.player_id;
    int team = Group(holder);
    if (Mode("blade")) {
        if (tick) AddPoints(b.carrier,team,Rule("carry_points"));
    } else if (b.team && b.team != team) {
        // Taking a rival's planted-objective item out of play forever would
        // deadlock one-sided rounds. A defending pickup sends it home.
        SpawnBlade(graph,b,b.home);
        return;
    } else {
        int target = -1;
        for (int i=0; i<int(g.zones.size()); ++i) {
            if (g.zones[i].owner != team && InZone(holder,g.zones[i])) { target = i; break; }
        }
        if (target != b.target) { b.target = target; b.arming = 0; }
        if (target >= 0) {
            g.pressures = true;
            b.arming += dt;
            if (b.arming >= Rule("arm_time")) {
                b.planted_by = b.carrier;
                b.team = team;
                b.planted = true;
                b.pos = g.zones[target].pos;
                b.timer = Rule("fuse");
                RemoveBlade(graph,b);
                if (b.timer <= 0) AdvanceBlade(graph,b,rows,0,false);
                return;
            }
        }
    }
    Marker(b.pos + vec3(0,1,0),b.arming > 0 ? "Arming" : "Carrier",team,0,b.arming/std::max(1,Rule("arm_time")),0,b.carrier);
    g.carriers.insert(b.carrier);
}
void Blades(SceneGraph* graph, const RosterRows& rows, float dt, bool tick) {
    auto& g = state.game;
    g.carriers.clear();
    g.pressures = false;
    for (auto& b : g.blades) {
        const int before = b.carrier;
        AdvanceBlade(graph,b,rows,dt,tick);
        if (b.carrier != before) state.score_changed = true;
    }
    for (int i=0; i<int(g.zones.size()); ++i) {
        bool planted = std::any_of(g.blades.begin(),g.blades.end(),[i](const Blade& b) {return b.planted && b.target == i;});
        Marker(g.zones[i].pos,"Pedestal",g.zones[i].owner,planted ? 0 : g.zones[i].radius,0,planted ? 0 : 1);
    }
    for (const auto& base : state.bases)
        if (std::none_of(g.zones.begin(),g.zones.end(),[&](const Zone& z) {return z.owner == base.team;}))
            Marker(base.pos,"Base",base.team);
    for (auto& p : rows) if (Present(p)) {
        const bool carried = g.carriers.count(p.player_id);
        Role(p,carried ? "carrier" : "");
        if (!p.is_bot || !CompetitiveSeatAlive(p.player_id)) continue;
        int team = Group(p);
        if (carried) {
            for (auto& zone : g.zones) if (zone.owner != team) { OrderBot(p,zone.pos,true); break; }
            continue;
        }
        float best = 1e12f;
        Blade* selected = nullptr;
        for (auto& b : g.blades) {
            float cost = distance_squared(Actor(p.object_id)->position,b.pos);
            if (b.planted) cost -= 5000;
            else if (b.team && b.team != team && b.carrier < 0) cost += 5000;
            if (cost < best) { best = cost; selected = &b; }
        }
        if (selected) {
            OrderBot(p,selected->pos,selected->planted && selected->team != team);
            auto* item = BladeItem(graph,selected->id);
            auto* actor = Actor(p.object_id);
            if (item && selected->carrier < 0 && !item->IsHeld() && !item->IsInFlight() &&
                (!selected->team || selected->team == team) && distance_squared(actor->position,selected->pos) < 2.25f &&
                WeaponInventory(graph,actor).FreeHands() == 2 && actor->HasFunction("void AttachWeapon(int)") &&
                !graph->bullet_world_->CheckRayCollision(actor->position,selected->pos)) {
                actor->Execute("AttachWeapon(" + std::to_string(selected->id) + ");");
            }
        }
    }
}
void UpdateObjectives(SceneGraph* graph, const RosterRows& rows, float now) {
    auto& g = state.game;
    auto teams = Teams(rows);
    const float dt = std::max(0.f,now - g.last);
    g.last = now;
    // Orders expire if a bot changes roles (for example, after planting).
    // Without this a former carrier keeps sprinting to its previous target.
    if (!Net()->IsCTF()) for (const auto& p : rows) if (p.is_bot && Present(p)) {
        auto* bot = Actor(p.object_id);
        if (bot->ASHasVar("ctf_has_goal")) bot->ASSetBoolVar("ctf_has_goal",false);
        if (bot->ASHasVar("pvp_prioritize_goal")) bot->ASSetBoolVar("pvp_prioritize_goal",false);
    }
    bool tick = now >= g.tick;
    if (tick) g.tick = std::max(now, g.tick + 1);
    if (g.moving || (Rule("move_time") > 0 && now >= g.move)) {
        MoveZone();
        g.moving = false;
    }
    std::string title;
    g.markers = Json::Value(Json::arrayValue);
    if (Net()->IsDeathmatch()) {
        int leader = Best(g.points);
        for (auto& player : rows) if (Present(player))
            Role(player,int(player.player_id) == leader ? "leader" : "");
        title = PvPRules::Title("deathmatch");
    } else if (Mode("blade") || Mode("assault")) {
        Blades(graph,rows,dt,tick);
        title = Mode("blade") ? "Heavenly Blade" : "Assault";
    } else if (Mode("hill") && !g.zones.empty()) {
        Hill(rows,tick);
        title = "King of the Hill";
    } else if (Mode("territories")) {
        Territories(rows,dt,tick);
        title = "Territories";
    } else if (Mode("infection")) {
        Infection(rows,teams);
        title = "Infection";
    } else if (Mode("vip")) {
        Vip(rows,teams);
        title = "VIP";
    } else if (Mode("juggernaut")) {
        Juggernaut(rows,now);
        title = PvPRules::Title("juggernaut");
    }
    if (!Net()->IsCTF()) CheckScores(teams);
    int length = Rule("time");
    int timer = length > 0 ? int(std::ceil(g.started + length - now)) : -1;
    bool defense_timer = Net()->IsCTF() && Net()->ModeSetting("og-online-ctf.asymmetric");
    if (!defense_timer && length > 0 && timer <= 0) {
        int extra = Rule("sudden_death");
        if (g.overtime < 0) g.overtime = now;
        if (!extra || !g.pressures || (extra > 0 && now >= g.overtime + extra)) {
            int winner = Best(state.round_points);
            if (Mode("territories") && Rule("asymmetric") &&
                std::any_of(g.zones.begin(),g.zones.end(),[&](const Zone& z){return z.owner == g.defender;})) winner = g.defender;
            if (Mode("assault") && Rule("bomb_mode") == 1 && winner < 0) winner = g.defender;
            Finish(winner);
        }
        title += "   Overtime";
    } else if (timer > 0) {
        title += "   " + std::to_string(timer/60) + (timer%60 < 10 ? ":0" : ":") + std::to_string(timer%60);
    }
    if (!Net()->IsCTF()) state.objective = title;
    if (state.pending_finish) state.score_changed = true;
}
