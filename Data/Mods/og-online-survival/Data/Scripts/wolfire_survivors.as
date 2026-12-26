// Wolfire Survivors. Simulation time only, including when the host changes.
// SPDX-License-Identifier: Apache-2.0

// All teams face bosses on the same clock. Their first, second, etc.
// clears each count only once toward global performance and budget growth.
int MostBossesDefeated() {
    int highest = 0;
    for (uint i = 0; i < scores.length(); ++i) highest = max(highest, scores[i].waves);
    return highest;
}

string BossKey(int number) {
    return "survival:" + GetCurrLevelRelPath() + ":boss:" + number;
}

Forecast@ NextArrival(int team) {
    for (uint i = 0; i < forecasts.length(); ++i)
        if (forecasts[i].team == team) return forecasts[i];
    return null;
}

JSONValue ArrivalQuote(TeamScore@ score, int members, bool boss) {
    int seed = LobbyGetModeSetting("survival_seed");
    uint sequence = WaveSeed(seed, score.team, score.serial + 1);
    return DirectorWaveQuote(mod_id, int(sequence & 0x7fffffff), StreamTier(), 1, 1,
                             score.team, members, int(RunSeconds()), boss,
                             boss_multiplier, arrival_delay_ms, max_reduction, tier_seconds);
}

// One advance purchase per team. Spawning the current fighter commits the
// next deadline, so a late join or a slow upload cannot reroll the quote.
void PlanArrivals(const array<PlayerState> &in seats) {
    for (int i = int(forecasts.length()) - 1; i >= 0; --i)
        if (eliminated.find(forecasts[i].team) >= 0) DiscardForecast(i);
    for (uint i = 0; i < teams.length(); ++i) {
        int team = teams[i];
        if (eliminated.find(team) >= 0 || NextArrival(team) !is null) continue;
        int count = Members(seats, team, true).length();
        if (count == 0) continue;
        TeamScore@ score = ScoreFor(team);
        JSONValue q = ArrivalQuote(score, count, false);
        Forecast@ f = Forecast();
        f.team = team; f.members = count; f.battery = f.wave = f.total = 1;
        f.seed = LobbyGetModeSetting("survival_seed");
        f.delay_ms = q["delay_ms"].asInt();
        f.fighters = Purchase(q, team);
        if (score.serial > 0) score.next_mob = the_time + 0.001f * f.delay_ms;
        f.Queue();
        forecasts.insertLast(f);
        plans_changed = true;
    }
}

// Share the actor list with normal Survival for placement, patrols, saves
// and cleanup. No round, battery, victory camera or shop transition here.
bool AdvanceArrivals(const array<PlayerState> &in seats) {
    if (waves.isEmpty()) {
        Wave@ roster = Wave();
        roster.number = 1;
        waves.insertLast(roster);
    }
    Wave@ active = waves[0];
    active.teams = teams;
    bool boss = boss_frequency > 0 && the_time >= boss_due;
    bool changed = false;
    if (boss) {
        boss_due += boss_interval;
        level.SendMessage("ohl survival countdown 1");
    }
    PlanArrivals(seats);
    for (uint i = 0; i < teams.length(); ++i) {
        int team = teams[i];
        if (eliminated.find(team) >= 0) continue;
        TeamScore@ score = ScoreFor(team);
        Raider@ r;
        if (boss) {
            // A boss cuts in front of the paid regular order, never consumes it.
            JSONValue q = ArrivalQuote(score, Members(seats, team, true).length(), true);
            array<Raider@> order = Purchase(q, team);
            if (order.isEmpty()) continue;
            @r = order[0];
        } else {
            if (the_time < score.next_mob || (boss_frequency > 0 && boss_due - the_time < 1.0f)) continue;
            bool blocked = false;
            for (uint j = 0; j < active.remaining.length(); ++j) {
                Raider@ previous = active.remaining[j];
                if (previous.team == team && (previous.boss || previous.id < 0)) { blocked = true; break; }
            }
            if (blocked) continue;
            Forecast@ f = NextArrival(team);
            if (f is null || f.fighters.isEmpty()) continue;
            @r = f.fighters[0];
            forecasts.removeAt(forecasts.findByRef(f));
        }
        r.slot = ++score.serial;
        if (score.serial == 1) score.last_contact = the_time;
        active.remaining.insertLast(r);
        changed = true;
    }
    if (changed) Online_CaptureEnemyDifficulty(false);
    return changed;
}

// Only enemy-issued gear ages. Switching between a player's hands, a belt,
// flight and the ground does not restart its clock. An enemy taking it does.
void RecycleWeapons() {
    if (sale_ms == 0) return;
    int now = int(1000.0f * RunSeconds());
    array<int>@ items = GetObjectIDsType(_item_object);
    for (uint i = 0; i < items.length(); ++i) {
        int id = items[i];
        ScriptParams@ p = ReadObjectFromID(id).GetScriptParams();
        if (p.HasParam("Progression Issued Weapon") || p.HasParam("Progression Issued To Slot") ||
            p.HasParam("Survival Recycled")) continue;
        // Scaling can issue an additional blade after deployment.
        if (!p.HasParam("Survival Weapon") && p.HasParam("Campaign Weapon Owner")) {
            int source = Online_FromSharedID(p.GetInt("Campaign Weapon Owner"));
            if (!MovementObjectExists(source)) continue;
            ScriptParams@ origin = ReadObjectFromID(source).GetScriptParams();
            if (!origin.HasParam("Survival Team")) continue;
            p.SetInt("Survival Weapon", 1);
            p.SetInt("Survival Weapon Team", origin.GetInt("Survival Team"));
        }
        if (!p.HasParam("Survival Weapon")) continue;
        int holder = ReadItemID(id).HeldByWhom();
        if (MovementObjectExists(holder) && ReadObjectFromID(holder).GetScriptParams().HasParam("Survival Slot")) {
            if (p.HasParam("Survival Loose Since")) p.Remove("Survival Loose Since");
            continue;
        }
        if (!p.HasParam("Survival Loose Since")) p.SetInt("Survival Loose Since", now);
        if (now - p.GetInt("Survival Loose Since") < sale_ms) continue;
        int team = p.HasParam("Survival Weapon Team") ? p.GetInt("Survival Weapon Team") : 1;
        if (ProgressionRecycleWeapon(id, team, holder)) QueueDeleteObjectID(id);
    }
}
