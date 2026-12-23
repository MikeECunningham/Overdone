// License: Apache-2.0
// These built-in entry menus already have equivalent map cards. Other
// campaigns need their own script to choose a starting level.
bool CampaignHasCustomEntry(const string &in menu) {
    return menu != "" && menu != "standard_campaign_menu.as" && menu != "therium_campaign_menu.as" &&
           menu != "arena_campaign_menu.as" && menu != "arena_multiplayer_menu.as";
}
