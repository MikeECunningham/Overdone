#include <Online/progression_economy.h>
#include <Online/level_progress.h>
#include <Online/wallet_json.h>
#include <limits>
#include <Online/friendly_progression.h>
#include <tut/tut.hpp>

namespace tut {
struct xp_economy_data {};
typedef test_group<xp_economy_data> xp_group;
xp_group xp_tests("FriendlyProgression");
typedef xp_group::object xp_test;
template<> template<> void xp_test::test<1>() {
    using namespace FriendlyProgression;
    Wallet wallet;
    wallet.Earn(16, false);
    ensure_equals(wallet.held, 0.);
    wallet.Commit();
    wallet.Commit();
    ensure_equals(wallet.commit_serial, 1u);
    ensure_equals(wallet.held, 16.);
    ensure_equals(wallet.pooled, 0.);
    wallet.Earn(-30, true);
    ensure_equals(wallet.held, 0.);
    wallet.Earn(99999999., true);
    wallet.Earn(16., false);
    wallet.Commit();
    ensure_equals("bank and checkpoint earnings cross 100 million", wallet.held, 100000015.);
    wallet.Earn(4294967296., false);
    wallet.Commit();
    ensure_equals("balances and commit amounts support more than 32 bits", wallet.held, 4394967311.);
}
template<> template<> void xp_test::test<2>() {
    using namespace FriendlyProgression;
    ensure("one ordinary Arena victory affords a starting stat", Reward(16,.5,0,1,1,0) >= StatPrice(0,16,5,2));
    ensure("spawn weapons and physical armor raise the bounty", Reward(16,.5,.5,1,1,0) > Reward(16,.5,0,1,1,0));
    ensure("effective enemy scaling raises the reward", Reward(10,.5,.5,2,1,.25) > Reward(10,.5,.5,1,1,0));
    for (unsigned slot = 0; slot < 9; ++slot) {
        int tier = ArmorProtection::NextShopMaterial(slot, 0);
        ensure_equals(tier, int(slot < 3 ? ArmorProtection::Chitin : ArmorProtection::Wood));
        for (; tier < ArmorProtection::Grey; ++tier)
            ensure_equals(ArmorProtection::NextShopMaterial(slot, tier), tier + 1);
        ensure_equals(ArmorProtection::NextShopMaterial(slot, tier), 0);
    }
    ensure_equals(ArmorProtection::RestoredShopMaterial(3, 2), int(ArmorProtection::Wood));
    ensure_equals(ArmorProtection::RestoredShopMaterial(2, 1), int(ArmorProtection::Dog));
    ensure_equals(ArmorProtection::RestoredShopMaterial(3, 2, false), int(ArmorProtection::Chitin));
    ensure_equals(ArmorPrice(3, ArmorProtection::Wood), 80);
    ensure_equals(ArmorPrice(3, ArmorProtection::Chitin), 160);
    ensure_equals(ArmorPrice(3, ArmorProtection::Dog), 240);
    ensure_equals(ArmorPrice(3, ArmorProtection::Grey), 400);
    ensure("recruit prices more than double for this team", RecruitPrice(2,2400,2.25) > 2 * RecruitPrice(1,2400,2.25));
    ensure("stat marginal price accelerates", StatPrice(5,16,5,2)-StatPrice(4,16,5,2) > StatPrice(1,16,5,2)-StatPrice(0,16,5,2));
}
template<> template<> void xp_test::test<3>() {
    Json::Value snapshot(Json::objectValue);
    snapshot["v"] = 2;
    snapshot["shop"] = Json::UInt(0); snapshot["attempt"] = Json::UInt(0);
    snapshot["open"] = snapshot["final"] = snapshot["loop"] = false;
    snapshot["ms_left"] = -1.0;
    snapshot["ready"] = snapshot["players"] = snapshot["teams"] = Json::Value(Json::arrayValue);
    ensure("older snapshots may omit derived scales", FriendlyProgression::Restore(snapshot, true));
    for (Json::Value invalid : {Json::Value(), Json::Value(1), Json::Value("scale"), Json::Value(Json::objectValue)}) {
        snapshot["xp_scales"] = invalid;
        ensure("present scale containers must be arrays", !FriendlyProgression::Restore(snapshot, true));
    }
    for (Json::Value invalid : {Json::Value(), Json::Value(1), Json::Value("row"), Json::Value(Json::arrayValue)}) {
        snapshot["xp_scales"] = Json::Value(Json::arrayValue);
        snapshot["xp_scales"].append(invalid);
        ensure("scalar scale rows fail without throwing", !FriendlyProgression::Restore(snapshot, true));
    }
    snapshot["xp_scales"] = Json::Value(Json::arrayValue);
    snapshot["xp_scales"].resize(8193);
    ensure("oversized arrays are rejected", !FriendlyProgression::Restore(snapshot, true));
    Json::Value row;
    row["player"] = Json::UInt(3); row["world_remaining"] = 100.0;
    row["encounter_expected"] = 32.0; row["encounter_label"] = "Current encounter";
    snapshot["xp_scales"] = Json::Value(Json::arrayValue);
    snapshot["xp_scales"].append(row);
    ensure("bounded scales pass preflight", FriendlyProgression::Restore(snapshot, true));
    snapshot["xp_scales"].append(row);
    ensure("duplicate player scales are rejected", !FriendlyProgression::Restore(snapshot, true));
    snapshot["xp_scales"].resize(1);
    snapshot["xp_scales"][0]["world_remaining"] = -1;
    ensure("negative reward estimates are rejected", !FriendlyProgression::Restore(snapshot, true));
}
template<> template<> void xp_test::test<4>() {
    using namespace FriendlyProgression;
    const double baseline = FreeRewardBudget(0, 2400);
    ensure_equals("a 50 XP gap quarters tier weight at base Luck", FreeRewardTierRatio(50, baseline), .25);
    ensure_equals("each additional 50 XP halves the odds again", FreeRewardTierRatio(100, baseline), .125);
    ensure("an extreme gap stays bounded", FreeRewardTierRatio(50000000, baseline) >= 0.);
    for (int rank = 1; rank <= kMaxRank; ++rank) {
        const double ratio = FreeRewardTierRatio(250, FreeRewardBudget(rank, 2400));
        ensure("Luck improves expensive tiers", ratio > FreeRewardTierRatio(250, FreeRewardBudget(rank - 1, 2400)));
        ensure("a higher tier always has less than half the previous tier's weight", ratio < .5);
    }
    ensure_equals("reward values respect modded recruit price", FreeRewardBudget(20, 3600), 3600.);
}

template<> template<> void xp_test::test<5>() {
    using namespace FriendlyProgression;
    Wallet wallet;
    wallet.Earn(40, true);
    wallet.Earn(25.5, false);
    wallet.Lose(16, true);
    ensure_equals("a funded defeat preserves the bank", wallet.held, 40.);
    ensure_equals("unused pool remains until reset or banking", wallet.pooled, 9.5);
    wallet.Lose(16, true);
    ensure_equals("only the unpaid 6.5 XP reaches the bank", wallet.held, 33.5);
    ensure_equals(wallet.pooled, 0.);
    wallet.Earn(16, false);
    wallet.Lose(16, true);
    ensure_equals("an exact pool covers the whole defeat", wallet.held, 33.5);
    ensure_equals(wallet.pooled, 0.);
    wallet.Lose(16, false);
    ensure_equals("damage cannot spill into the bank", wallet.held, 33.5);
    wallet.Lose(16, true);
    ensure_equals("an empty pool leaves the full defeat cost", wallet.held, 17.5);
    wallet.Lose(32, true);
    ensure_equals("the bank cannot go into debt", wallet.held, 0.);
    ensure_equals("losses never produce a checkpoint commit", wallet.commit_serial, 0u);
}
template<> template<> void xp_test::test<6>() {
    using namespace FriendlyProgression;
    for (const RankGains curve : {kDurabilityGain, kDamageGain, kSpeedGain, kThrowDistanceGain, kThrowSpeedGain, kStealthGain, kLuckGain}) {
        ensure_equals("untrained stat", curve.Total(0), 0.);
        ensure("first rank gives the largest advertised gain", std::abs(curve.Next(0) - curve.first) < 1e-12);
        for (int owned = 0; owned < kMaxRank * 2; ++owned) {
            const double gain = curve.Total(owned + 1) - curve.Total(owned);
            ensure("card gain equals the actual increase", std::abs(gain - curve.Next(owned)) < 1e-12);
            if (owned + 1 < kMinimumGainRank)
                ensure("the next gain decreases", curve.Next(owned) > curve.Next(owned + 1));
            else
                ensure_equals("all later ranks give the minimum", curve.Next(owned), curve.minimum);
        }
        ensure("minimum gain stays positive", curve.minimum > 0);
    }
    ensure("max personal stealth still allows detection", std::abs(StealthRangeMultiplier(kMaxRank) - .20) < 1e-6);
    ensure("stacked personal and team ranks still allow detection", StealthRangeMultiplier(2 * kMaxRank) > 0.f);
}

template<> template<> void xp_test::test<7>() {
    using namespace FriendlyProgression;
    for (int rank = 0; rank <= kMaxRank; ++rank) {
        ensure_equals(FreeRewardChoices(rank), rank < 6 ? 1 : rank < 20 ? 2
                                                          : rank < 40   ? 3
                                                                        : 4);
        ensure_equals(2 * kPassiveStealthGain.Total(rank), kStealthGain.Total(rank));
    }
    ensure_equals(WeaponRarity(400), 0);
    ensure_equals(WeaponRarity(800), 1);
    ensure_equals(WeaponRarity(1000), 2);
    ensure_equals(WeaponRarity(1900), 3);
    ensure_equals(WeaponRarity(3000), 4);
    ensure_equals(HeldSalePrice(1250), 313.);
    ensure_equals(HeldSalePrice(1900), 475.);
    ensure_equals(FloorSalePrice(1901), 191.);
    ensure_equals(FloorSalePrice(3000), 300.);
    ensure_equals(kEarnedXP * 16, 20.);
}

template <>
template <>
void xp_test::test<9>() {
    SessionStats::Ranks base, bonus;
    base.damage = 3;
    bonus.damage = -4;
    bonus.speed = 13;
    base.speed = 48;
    SessionStats::Apply(base, bonus);
    ensure_equals(base.damage, 0);
    ensure_equals(base.speed, 50);
    Json::Value rows;
    rows["3"]["speed"] = -3;
    ensure(SessionStats::Valid(rows));
    rows["03"]["speed"] = 1;
    ensure(!SessionStats::Valid(rows));
    rows.removeMember("03");
    rows["3"]["speed"] = -51;
    ensure(!SessionStats::Valid(rows));
}

template <>
template <>
void xp_test::test<8>() {
    Currency::Wallet wallet;
    wallet.Earn(3.25, true);
    wallet.Earn(9.5, false);
    ensure(!wallet.Spend(3.5));
    ensure(!wallet.Spend(-1.0));
    ensure(!wallet.Spend(std::numeric_limits<double>::quiet_NaN()));
    ensure_equals(wallet.held, 3.25);
    ensure_equals(wallet.pooled, 9.5);
    wallet.Commit();
    ensure(wallet.Spend(12.75));
    ensure_equals(wallet.held, 0.);
    Json::Value book;
    auto& row = book["silver"]["slot:1"];
    row = Currency::WriteWallet(wallet);
    ensure(Currency::ValidBook(book));
    wallet.Earn(7., true);
    row["held"] = -1;
    ensure(!Currency::ValidBook(book));
    ensure(!Currency::ReadWallet(row, wallet));
    ensure_equals(wallet.held, 7.);
    wallet.Earn(2., false);
    wallet.Discard();
    ensure_equals(wallet.pooled, 0.);
    ensure_equals(wallet.held, 7.);
    ensure(!wallet.Credit(-5., true));
    ensure(!wallet.Credit(Currency::Wallet::kMaximum, false));
    ensure(wallet.Credit(Currency::Wallet::kMaximum - 7., false));
    ensure(!wallet.Credit(1., true));
    wallet.Commit();
    ensure_equals(wallet.held, double(Currency::Wallet::kMaximum));
    ensure(!wallet.Spend(.01));
    ensure(wallet.Spend(Currency::Wallet::kMaximum));
}

template <>
template <>
void xp_test::test<11>() {
    using namespace FriendlyProgression;
    int triples = 0, fives = 0;
    for (unsigned i = 0; i < 10000; ++i) {
        const int count = BossChestSize(kStartingLuck, i);
        ensure(count == 1 || count == 3 || count == 5);
        ensure(BossChestSize(kMaxRank, i) >= count);
        triples += count == 3;
        fives += count == 5;
    }
    ensure_equals(triples, 750);
    ensure_equals(fives, 100);
    ensure_equals(BossChestSize(kMaxRank, 363), 5);
    ensure_equals(BossChestSize(kMaxRank, 2213), 3);
    ensure_equals(BossChestSize(kMaxRank, 2214), 1);
}

template <>
template <>
void xp_test::test<12>() {
    using namespace FriendlyProgression;
    constexpr auto pace = LevelPace::Continuous;
    const double hit = kEarnedXP * EncounterBounty(16., 1, false);
    LevelProgress solo, team;
    ensure_equals(LevelProgress::Target(0, 1, pace), 20000LL);
    ensure_equals(solo.Add(hit, 1, pace, true), 1);  // A takedown with no damage XP.
    ensure_equals(solo.xp, 0LL);
    ensure_equals(solo.Add(hit, 1, pace), 0);
    ensure_equals(solo.Add(hit, 1, pace, true), 0);
    ensure_equals(solo.xp, 30000LL);
    ensure_equals(solo.Add(hit, 1, pace), 1);
    ensure_equals(solo.Add(60 + 80 + 100 + 0.125, 1, pace), 3);
    ensure_equals(solo.pending, 5);
    ensure_equals(solo.xp, 125LL);

    ensure_equals(team.Add(hit, 3, pace), 0);
    ensure_equals(team.Add(hit, 3, pace, true), 1);
    ensure_equals(team.xp, 10000LL);
    ensure_equals(team.Add(hit, 3, pace, true), 0);
    ensure_equals(team.xp, 30000LL);
    ensure_equals(team.Add(89.999, 3, pace), 0);
    ensure_equals(team.Add(.001, 3, pace), 1);
    ensure_equals(team.Add(-300, 3, pace), 0);
    ensure_equals(team.pending, 2);
    ensure_equals(team.xp, 0LL);
}

template <>
template <>
void xp_test::test<10>() {
    using namespace FriendlyProgression;
    LevelProgress solo, team;
    ensure_equals(FreeRewardChoices(kStartingLuck), 2);
    ensure_equals(solo.Add(74.999, 1), 0);
    ensure_equals(solo.Add(.001, 1), 1);
    ensure_equals(solo.Add(100 + 125 + 150 + 175 + 17.25, 1), 4);
    ensure_equals(solo.pending, 5);
    ensure_equals(solo.xp, 17250LL);
    ensure_equals(solo.Add(-1000, 1), 0);
    ensure_equals(solo.xp, 0LL);
    ensure_equals(solo.level, 5);
    ensure_equals(solo.pending, 5);
    ensure_equals(team.Add(224, 3), 0);
    ensure_equals(team.Add(1, 3), 1);
    ensure_equals(team.Add(299, 3), 0);
    ensure_equals(team.Add(1, 3), 1);
    ensure_equals(EncounterBounty(16., 2, false), 16.);
    ensure(EncounterBounty(16., 32, true) > EncounterBounty(16., 32, false));
    ensure(ClearReward(100., 12) > ClearReward(100., 6));
}
}
