#include "encounter_director.as"

void Init(string level_name) {}

void OnDirector(const JSONValue &in request, JSONValue &out edit) {
    JSONValue q = request;
    string source = q["source"].asString();
    bool configure = q["stage"].asString() == "budget";
    if (q["task"].asString() == "refit") {
        if (source == "other-category" && configure) {
            edit["prices"]["ai"] = JSONValue(3);
            return;
        }
        if (source == "expensive") {
            if (configure) edit["prices"]["stats"] = JSONValue(1);
            else {
                edit["units"] = q["units"];
                edit["units"][0]["upgrades"] = JSONValue(DirectorWithRank(0, DirectorEndurance, 3));
            }
            return;
        }
        if (source != "retrain" && source != "redirect") return;
        if (configure) {
            edit["exclusive"] = JSONValue(true);
            edit["options"] = JSONValue(1 << DirectorPower);
            return;
        }
        // A review may revise purchases but cannot redirect a refit.
        edit["units"] = q["units"];
        if (source == "redirect") edit["units"][0]["id"] = JSONValue(-1);
        edit["units"][0]["upgrades"] = JSONValue(DirectorWithRank(0, DirectorPower, 1));
        return;
    }
    if (source == "add" && configure) {
        edit["bonus"] = JSONValue(3);
        return;
    }
    if (source == "takeover" || source == "tie") {
        edit["priority"] = JSONValue(source == "tie" ? 4 : 5);
        if (configure) {
            edit["exclusive"] = JSONValue(true);
            edit["budget"] = JSONValue(8);
            edit["options"] = JSONValue(1 << DirectorAerial);
            edit["prices"]["count"] = JSONValue(2);
        } else {
            edit["units"] = JSONValue(JSONarrayValue);
            edit["units"].append(DirectorRecruit(0, -1, 0, 0));
            edit["units"].append(DirectorRecruit(1, -1, DirectorWithRank(0, DirectorAerial, 2), 0));
        }
        return;
    }
    if (source == "restricted") {
        if (configure) {
            edit["prices"]["count"] = JSONValue(0);
            edit["prices"]["species"] = JSONValue(0);
            edit["prices"]["weapons"] = JSONValue(0);
        } else {
            edit["units"] = JSONValue(JSONarrayValue);
            edit["units"].append(DirectorRecruit(5));
        }
        return;
    }
    if ((source == "bad-price" || source == "unknown-price") && configure) {
        edit["budget"] = JSONValue(100);
        if (source == "bad-price") edit["prices"]["stats"] = JSONValue(5);
        else edit["prices"]["bogus"] = JSONValue(2);
        return;
    }
    if (source == "bad-mask" && configure) {
        edit["exclusive"] = JSONValue(true);
        edit["options"] = JSONValue(-1);
        edit["budget"] = JSONValue(1000);
        return;
    }
    if (configure) return;
    JSONValue rows(JSONarrayValue);
    if (source == "overpriced") rows.append(DirectorRecruit(5));
    else if (source == "forbidden") rows.append(DirectorRecruit(1, -1, 1));
    else if (source == "lone") rows.append(DirectorRecruit(0, -1, 0, 0));
    else if (source == "invalid") rows.append(DirectorRecruit(200));
    else if (source == "partial") {
        rows.append(DirectorRecruit(1));
        rows.append(DirectorRecruit(0, 42));
    } else return;
    edit["units"] = rows;
}
