// Shared by the pre-game roster and the in-game Players screen.
// License: Apache-2.0.
JSONValue PartySnapshot() {
    JSON doc;
    doc.parseString(LobbyPartyView());
    return doc.getRoot();
}

bool PartyContains(JSONValue &in entries, uint id) {
    for(uint i=0; i<entries.size(); ++i)
        if(uint(entries[i].asInt()) == id) return true;
    return false;
}
