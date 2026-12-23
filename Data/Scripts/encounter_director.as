// Reusable, host-side director for level scripts. The native shop supplies the
// prices and default purchases. A caller chooses when to plan and when to deploy.
// SPDX-License-Identifier: Apache-2.0

enum DirectorOption {
    DirectorEndurance, DirectorPower, DirectorTraining, DirectorProtection,
    DirectorArmament, DirectorThrowDistance, DirectorThrowSpeed, DirectorJudgment,
    DirectorFeints, DirectorJumpKicks, DirectorAerial, DirectorThrows
}
const int DirectorAll = (1 << 12) - 1;
const int DirectorEscortPrice = 2;

// All hooks see the same input at each stage. Apply contributions in path
// order. A valid takeover wins over contributions, highest priority first.
// A tie keeps the first response, independently of the mod activation order.
int DirectorPriority(JSONValue reply) {
    return reply.isMember("priority") && reply["priority"].isInt() ? reply["priority"].asInt() : 0;
}

// Price changes are optional and composable. Extension authors address
// categories by name. Only the native calls need a compact price code.
const array<string> director_categories = {"ai", "stats", "armor", "weapons", "count", "species"};
int DirectorRate(JSONValue request, const string &in name) {
    return request.isMember("prices") && request["prices"].isMember(name) ? request["prices"][name].asInt() : 2;
}
int DirectorPrices(JSONValue request) {
    int code = 0;
    for (uint i = 0; i < director_categories.length(); ++i)
        code |= DirectorRate(request, director_categories[i]) << (3 * i);
    return code;
}

bool DirectorPolicyValid(JSONValue edit, bool wave) {
    if (edit.isMember("prices")) {
        JSONValue prices = edit["prices"];
        if (!prices.isObject()) return false;
        array<string> keys = prices.getMemberNames();
        for (uint i = 0; i < keys.length(); ++i) {
            JSONValue rate = prices[keys[i]];
            if (director_categories.find(keys[i]) < 0 || !rate.isInt() || rate.asInt() < 0 || rate.asInt() > 4)
                return false;
        }
    }
    return (!edit.isMember("options") || (edit["options"].isInt() && (edit["options"].asInt() & ~DirectorAll) == 0))
        && (!edit.isMember("bonus") || edit["bonus"].isInt())
        && (!edit.isMember("budget") || (edit["budget"].isInt() && edit["budget"].asInt() >= (wave ? 1 : 0)))
        && (!edit.isMember("seed") || edit["seed"].isInt())
        && (!edit.isMember("exclusive") || edit["exclusive"].isBool())
        && (!edit.isMember("priority") || edit["priority"].isInt());
}

JSONValue DirectorConfigure(JSONValue request) {
    // A partial price edit must never reprice an unrelated purchase.
    // Begin every quote with explicit defaults, even without Scaling.
    for (uint i = 0; i < director_categories.length(); ++i) {
        string name = director_categories[i];
        if (!request.isMember("prices") || !request["prices"].isMember(name))
            request["prices"][name] = JSONValue(2);
    }
    request["stage"] = JSONValue("budget");
    JSONValue replies;
    level.DirectorHooks(request, replies);
    bool wave = request["task"].asString() == "wave";
    int takeover = -1, priority = 0;
    for (int i = 0; i < int(replies.size()); ++i) {
        JSONValue edit = replies[i];
        if (!DirectorPolicyValid(edit, wave) || !edit.isMember("exclusive") || !edit["exclusive"].asBool()) continue;
        if (takeover < 0 || DirectorPriority(edit) > priority) {
            takeover = i;
            priority = DirectorPriority(edit);
        }
    }
    int64 budget = request["budget"].asInt();
    int options = request["options"].asInt();
    for (int i = 0; i < int(replies.size()); ++i) {
        if (takeover >= 0 && takeover != i) continue;
        JSONValue edit = replies[i];
        if (!DirectorPolicyValid(edit, wave)) continue;
        if (edit.isMember("budget")) budget = edit["budget"].asInt();
        if (edit.isMember("bonus")) budget += edit["bonus"].asInt();
        if (edit.isMember("options")) {
            if (takeover >= 0) options = edit["options"].asInt();
            else options |= edit["options"].asInt();
        }
        if (edit.isMember("prices")) {
            array<string> keys = edit["prices"].getMemberNames();
            for (uint j = 0; j < keys.length(); ++j)
                request["prices"][keys[j]] = edit["prices"][keys[j]];
        }
        if (edit.isMember("seed")) request["seed"] = edit["seed"];
    }
    int minimum = wave ? 1 : 0;
    request["budget"] = JSONValue(budget > 2147483647 ? 2147483647 : budget < minimum ? minimum : int(budget));
    request["options"] = JSONValue(options);
    return request;
}

// A hook replaces a whole proposal or none of it. Check the quoted stock,
// purchase limits, option mask, tether indices and total including crowding.
bool DirectorAccept(JSONValue request, JSONValue units) {
    if (!units.isArray() || units.size() == 0) return false;
    bool wave = request["task"].asString() == "wave";
    if (!wave && units.size() != request["targets"].size()) return false;
    int64 left = request["budget"].asInt();
    int prices = DirectorPrices(request);
    int count_rate = DirectorRate(request, "count");
    int last_group = -1;
    for (int i = 0; i < int(units.size()); ++i) {
        JSONValue u = units[i];
        if (!u.isObject() || !u["upgrades"].isInt64()) return false;
        int64 upgrades = u["upgrades"].asInt64();
        int options = request["options"].asInt();
        if (wave) {
            if (!u["kind"].isInt() || !u["weapon"].isInt() || !u["squad"].isInt()) return false;
            int kind = u["kind"].asInt(), weapon = u["weapon"].asInt(), squad = u["squad"].asInt();
            int price = DirectorUnitPrice(kind, weapon, prices);
            if (price < 0 || squad < -1 || squad > i) return false;
            if (kind == 5 || weapon >= 0) options &= ~(1 << DirectorArmament);
            left -= price;
            left -= DirectorCrowding(i, count_rate, request["battery"].asInt());
            if (squad == i) {
                if (i+1 >= int(units.size()) || !units[i+1].isObject() ||
                    !units[i+1]["squad"].isInt() || units[i+1]["squad"].asInt() != i) return false;
            } else if (squad >= 0) {
                if (squad != last_group) return false;
                left -= DirectorEscortPrice;
            }
            last_group = squad;
        } else {
            JSONValue target = request["targets"][i];
            if (!u["id"].isInt() || u["id"].asInt() != target["id"].asInt()) return false;
            options &= target["options"].asInt();
        }
        if (!DirectorValid(upgrades, options)) return false;
        int cost = Online_EnemyUpgradeCost(upgrades, prices);
        if (cost < 0) return false;
        left -= cost;
        if (left < 0) return false;
    }
    return true;
}

JSONValue DirectorReview(JSONValue request, JSONValue proposed) {
    request["stage"] = JSONValue("review");
    request["units"] = proposed;
    JSONValue replies;
    level.DirectorHooks(request, replies);
    int selected = -1, priority = 0;
    for (int i = 0; i < int(replies.size()); ++i) {
        JSONValue edit = replies[i];
        if (!edit.isMember("units") || (edit.isMember("priority") && !edit["priority"].isInt())) continue;
        int p = DirectorPriority(edit);
        if (selected >= 0 && p <= priority) continue;
        if (!DirectorAccept(request, edit["units"])) {
            Log(warning, "Rejected an invalid director proposal for " + request["source"].asString());
            continue;
        }
        selected = i;
        priority = p;
    }
    if (selected >= 0) return replies[selected]["units"];
    return proposed;
}

JSONValue DirectorRecruit(int kind, int weapon = -1, int64 upgrades = 0, int squad = -1) {
    JSONValue unit;
    unit["kind"] = JSONValue(kind);
    unit["weapon"] = JSONValue(weapon);
    unit["upgrades"] = JSONValue(upgrades);
    unit["squad"] = JSONValue(squad);
    return unit;
}

JSONValue DirectorStock(int seed, int battery, int wave, int budget = -1, int options = 0, int prices = -1) {
    array<int> rows;
    if (budget < 0) budget = DirectorWaveBudget(battery, wave);
    if (prices < 0) prices = DirectorPrices(JSONValue());
    DirectorShop(seed, battery, wave, budget, options, prices, rows);
    JSONValue result(JSONarrayValue);
    for (uint i = 0; i < rows.length(); i += 5) {
        int64 upgrades = int64(rows[i+2]) | (int64(rows[i+4]) << 32);
        result.append(DirectorRecruit(rows[i], rows[i+1], upgrades, rows[i+3]));
    }
    return result;
}

// Party is information for an extension. The stock request is neutral, even
// if several players are present. It never reads the match clock or record.
JSONValue DirectorWaveQuote(const string &in source, int seed, int battery, int wave, int total, int team, int party) {
    JSONValue q;
    q["source"] = JSONValue(source);
    q["task"] = JSONValue("wave");
    q["seed"] = JSONValue(seed);
    q["team"] = JSONValue(team);
    q["party"] = JSONValue(max(1, party));
    q["battery"] = JSONValue(battery);
    q["wave"] = JSONValue(wave);
    q["waves"] = JSONValue(total);
    q["budget"] = JSONValue(DirectorWaveBudget(battery, wave, total));
    q["options"] = JSONValue(0);
    return DirectorConfigure(q);
}

// Keep the quote when budgeting ahead. Planning from it a second time must
// not run the budget hooks again or resample live settings.
JSONValue DirectorPlanWave(JSONValue q) {
    JSONValue stock = DirectorStock(q["seed"].asInt(), q["battery"].asInt(), q["wave"].asInt(),
                                    q["budget"].asInt(), q["options"].asInt(), DirectorPrices(q));
    return DirectorReview(q, stock);
}

JSONValue DirectorWave(const string &in source, int seed, int battery, int wave, int total, int team, int party) {
    return DirectorPlanWave(DirectorWaveQuote(source, seed, battery, wave, total, team, party));
}

// A newly deployed actor must keep its quoted plan, including a zero-cost
// plan. Otherwise an automatic budget pass could spend on it a second time.
void DirectorInstallOrder(int id, int64 plan) {
    if (!Online_IsHosting() || !MovementObjectExists(id) || !DirectorValid(plan, DirectorAll)) return;
    ScriptParams@ params = ReadObjectFromID(id).GetScriptParams();
    params.SetInt("Director Loadout", int(plan));
    params.SetInt("Director Drills", int(plan >> 32));
    if (plan != 0) level.GetScriptParams().SetInt("Director Orders", 1);
}

int64 DirectorCurrentOrder(int id, int64 fallback = 0) {
    if (!MovementObjectExists(id)) return fallback;
    ScriptParams@ params = ReadObjectFromID(id).GetScriptParams();
    if (!params.HasParam("Director Loadout") || !params.HasParam("Director Drills")) return fallback;
    int64 plan = int64(params.GetInt("Director Loadout")) | (int64(params.GetInt("Director Drills")) << 32);
    return DirectorValid(plan, DirectorAll) ? plan : fallback;
}

// Level-local, shared across script contexts. A mode can refresh its saved
// roster once per refit without polling every actor every tick.
int DirectorRevision() {
    ScriptParams@ params = level.GetScriptParams();
    return params.HasParam("Director Refits") ? params.GetInt("Director Refits") : 0;
}

bool DirectorTarget(int id) {
    if (id < 0 || !MovementObjectExists(id) || !Online_IsDifficultyEnemy(id)) return false;
    MovementObject@ actor = ReadCharacterID(id);
    return ReadObjectFromID(id).GetEnabled() && !actor.controlled && actor.HasVar("knocked_out") &&
        actor.GetIntVar("knocked_out") == 0 && actor.HasVar("campaign_vitality_mult");
}

int DirectorTargetOptions(int id) {
    int options = DirectorAll;
    MovementObject@ actor = ReadCharacterID(id);
    // Wolves cannot use the weapon catalog. Preserve existing equipment.
    if (!actor.HasVar("weapon_slots") || (actor.HasVar("species") && actor.GetIntVar("species") == 1))
        return options & ~(1 << DirectorArmament);
    for (int i = 0; i < 4; ++i)
        if (actor.GetArrayIntVar("weapon_slots", i) != -1) return options & ~(1 << DirectorArmament);
    return options;
}

// A mode calls this explicitly at a chosen boundary. Shared IDs give the same
// order for every permutation of the caller's list. Recheck all targets after
// script callbacks before installing a single order. No spawns or removals.
bool DirectorRefit(const string &in source, const array<int> &in actors, int budget, int options, int seed, int team = 0) {
    if (!Online_IsHosting() || actors.isEmpty() || budget < 0 || (options & ~DirectorAll) != 0) return false;
    array<int> keys;
    for (uint i = 0; i < actors.length(); ++i) {
        if (!DirectorTarget(actors[i])) return false;
        int key = Online_ToSharedID(actors[i]);
        if (key < 0 || Online_FromSharedID(key) != actors[i]) return false;
        keys.insertLast(key);
    }
    keys.sortAsc();
    JSONValue q;
    q["source"] = JSONValue(source);
    q["task"] = JSONValue("refit");
    q["team"] = JSONValue(team);
    q["budget"] = JSONValue(budget);
    q["options"] = JSONValue(options);
    q["seed"] = JSONValue(seed);
    q["targets"] = JSONValue(JSONarrayValue);
    for (uint i = 0; i < keys.length(); ++i) {
        if (i > 0 && keys[i-1] == keys[i]) return false;
        int id = Online_FromSharedID(keys[i]);
        if (actors.find(id) < 0) return false;
        JSONValue target;
        target["id"] = JSONValue(keys[i]);
        target["options"] = JSONValue(DirectorTargetOptions(id));
        target["upgrades"] = JSONValue(DirectorCurrentOrder(id));
        q["targets"].append(target);
    }
    q = DirectorConfigure(q);
    int left = q["budget"].asInt();
    int prices = DirectorPrices(q);
    JSONValue orders(JSONarrayValue);
    for (int i = 0; i < int(keys.length()); ++i) {
        JSONValue target = q["targets"][i];
        int remaining = int(keys.length()) - i;
        int share = left / remaining + (left % remaining > 0 ? 1 : 0);
        int allowed = q["options"].asInt() & target["options"].asInt();
        int64 plan = Online_BuyEnemyUpgrades(share, allowed, uint(q["seed"].asInt()) ^ uint(keys[i]), prices);
        left -= Online_EnemyUpgradeCost(plan, prices);
        JSONValue order;
        order["id"] = target["id"];
        order["upgrades"] = JSONValue(plan);
        orders.append(order);
    }
    orders = DirectorReview(q, orders);
    for (int i = 0; i < int(keys.length()); ++i) {
        int id = Online_FromSharedID(keys[i]);
        if (actors.find(id) < 0 || !DirectorTarget(id) ||
            !DirectorValid(orders[i]["upgrades"].asInt64(), DirectorTargetOptions(id))) return false;
    }
    for (int i = 0; i < int(keys.length()); ++i)
        DirectorInstallOrder(Online_FromSharedID(keys[i]), orders[i]["upgrades"].asInt64());
    level.GetScriptParams().SetInt("Director Refits", int(uint(DirectorRevision()) + 1));
    return true;
}
