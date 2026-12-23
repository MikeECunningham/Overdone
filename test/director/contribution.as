// The test installs the two hooks in reverse order.
#include "encounter_director.as"

void Init(string level_name) {}

void OnDirector(const JSONValue &in request, JSONValue &out edit) {
    JSONValue q = request;
    string source = q["source"].asString();
    if (source == "add" && q["stage"].asString() == "budget") {
        edit["bonus"] = JSONValue(2);
    } else if (source == "takeover" || source == "tie") {
        edit["priority"] = JSONValue(4);
        if (q["stage"].asString() == "budget") {
            edit["exclusive"] = JSONValue(true);
            edit["budget"] = JSONValue(1);
        } else {
            edit["units"] = JSONValue(JSONarrayValue);
            edit["units"].append(DirectorRecruit(1));
        }
    }
}
