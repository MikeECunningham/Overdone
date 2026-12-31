#include <Online/campaign_difficulty.h>
#include <Online/director_shop.h>
#include <tut/tut.hpp>

namespace tut {
struct campaign_difficulty_data {};
typedef test_group<campaign_difficulty_data> campaign_difficulty_group;
campaign_difficulty_group campaign_difficulty_tests("CampaignDifficulty");
typedef campaign_difficulty_group::object campaign_test;

template <>
template <>
void campaign_test::test<10>() {
    using namespace DifficultyDirector;
    // The Rust client checks the same quotes and rows, including both rank words.
    uint64_t digest = 0;
    auto word = [&](int value) { digest = digest * 1000003u + uint32_t(value); };
    for (int battery : {1, 2, 3, 4, 6, 11, 15, 16, 34, 64, 90}) {
        for (int wave = 1; wave <= Waves(battery); ++wave) {
            for (int rate = 0; rate <= 4; ++rate) {
                int prices = DirectorRates::Pack(rate, rate, rate, rate, rate, rate, 0, rate);
                for (int mask : {0, 31, 3968, AllowedOptions(true), AllOptions}) {
                    const int ceiling = mask == AllOptions ? Insane : Fixed;
                    for (int credit : {-4, 0, 7}) {
                        int seed = -257 * wave + battery * rate + credit;
                        int total = Waves(battery) + (credit > 0);
                        int left = Points(int64_t(Budget(battery, wave, total)) + credit);
                        auto units = Shop(seed, battery, wave, left, mask, prices, ceiling);
                        word(left);
                        word(int(units.size()));
                        ensure(!units.empty());
                        int i = 0;
                        for (const auto& u : units) {
                            ensure(Valid(u.upgrades, mask));
                            ensure(UnitPrice(u.kind, u.weapon, prices) >= 1 && Cost(u.upgrades, prices) >= 0);
                            if (u.squad >= 0 && u.squad != i) {
                                ensure(u.squad < i && units[u.squad].squad == u.squad);
                                left -= EscortPrice;
                            }
                            left -= UnitPrice(u.kind, u.weapon, prices) + Cost(u.upgrades, prices) + Crowding(i++, rate, battery);
                            word(u.kind);
                            word(u.weapon);
                            word(int(u.upgrades & BaseMask));
                            word(u.squad);
                            word(Drills(u.upgrades));
                        }
                        ensure(left >= 0);
                    }
                }
            }
        }
    }
    ensure_equals(digest, uint64_t(14660062245134947124ULL));
}

template <>
template <>
void campaign_test::test<11>() {
    using namespace DifficultyDirector;
    for (int option = 0; option < OptionCount; ++option) {
        Plan plan = WithRank(0, option, limits[option]);
        ensure_equals(GetRank(plan, option), limits[option]);
        ensure(Valid(plan, 1 << option));
        ensure_equals(Valid(plan, AllowedOptions(true)), option != Archetype);
        ensure_equals(Valid(plan, AllowedOptions(false)), option < Judgment);
        ensure(!Valid(plan, AllOptions ^ (1 << option)));
        ensure_equals(WithRank(plan, option, 0), Plan(0));
        ensure_equals(WithRank(plan, option, limits[option] + 1), Plan(-1));
    }
    const int ai = (1 << Training) | (AllOptions & ~AllowedOptions(false));
    const Plan expert = Buy(100, ai & AllowedOptions(false), 99);
    ensure_equals(Rank(expert, Training), limits[Training]);
    ensure_equals(int(Drills(expert)), 0);
    ensure(int(Drills(Buy(100, ai & AllowedOptions(true), 99))) != 0);
    ensure(!Valid(Plan(1) << 30, AllOptions));
    ensure(!Valid(Plan(1) << 48, AllOptions));
    ensure_equals(UnitPrice(5, 0), -1);
    ensure_equals(UnitPrice(-1, -1), -1);
    ensure_equals(Crowding(INT_MAX, 1, INT_MAX), INT_MAX);
    ensure_equals(Budget(INT_MAX, INT_MAX, 0), INT_MAX);
}

namespace {
using namespace DifficultyDirector;
CampaignDifficulty::Sample Policy(int income, int price) {
    CampaignDifficulty::Sample s;
    s.humans = 1;
    s.SetRates(DirectorRates::Pack(price, price, price, price, price, price, income, price));
    return s;
}
}  // namespace

template<> template<> void campaign_test::test<1>() {
    for (int income = 0; income <= 4; ++income) {
        auto s = Policy(income, 2);
        ensure_equals("a solo player is the baseline", Credits(s), 0);
        ensure_equals(Buy(Credits(s), Options(s), 31, s.rates), Plan(0));
        ensure_equals(Recruit(s, 20, false, 0, 31, 0).recruits, 0);
        ensure_equals(Recruit(s, 0, false, 0, 31, 0).remaining, 0);
        ensure_equals(Options(s), AllOptions);
    }
}

template<> template<> void campaign_test::test<2>() {
    for (int income = 0; income <= 4; ++income) {
        auto s = Policy(income, 0);
        s.humans = 5;
        s.bots = 11;
        s.pressure = 1.5f;
        int grant = Credits(s);
        ensure_equals("positive growth cannot re-enable a disabled stat", Options(s), 0);
        for (int price = 0; price <= 4; ++price) {
            s.SetRates(Policy(income, price).rates);
            ensure_equals("the price curve does not mint money", Credits(s), grant);
            if (!income) ensure_equals(grant, 15);
        }
    }
    for (int price = 0; price <= 4; ++price) {
        const auto reference = Policy(0, price);
        for (int income = 1; income <= 4; ++income) {
            const auto s = Policy(income, price);
            ensure_equals(Options(s), Options(reference));
            ensure_equals(Buy(30, AllOptions, 11, s.rates), Buy(30, AllOptions, 11, reference.rates));
        }
    }
}

template<> template<> void campaign_test::test<3>() {
    auto s = Policy(2, 2);
    for (s.humans = 1; s.humans <= 128; ++s.humans) {
        int previous = 0;
        for (s.bots = 0; s.bots <= 128; ++s.bots) {
            const int income = Credits(s);
            ensure(income >= previous && income <= 60);
            previous = income;
        }
    }
    ensure_equals(CampaignDifficulty::PartyAllyUnits(2, 0), CampaignDifficulty::PartyAllyUnits(1, 4));
    ensure_equals(CampaignDifficulty::PartyAllyUnits(INT_MIN, INT_MIN), 0);
    ensure_equals(CampaignDifficulty::PartyAllyUnits(INT_MAX, INT_MAX), 63 * 20);
    auto extra = [](int humans) { return CampaignDifficulty::ExtraPlayersForParty(humans, 0); };
    ensure("large parties taper off", extra(7) - extra(6) < extra(3) - extra(2));
}

template<> template<> void campaign_test::test<4>() {
    auto s = Policy(0, 0);
    s.SetRates(DirectorRates::Pack(0, 0, 0, 0, 2, 0));
    s.pressure = 4.0f;
    for (int rank = CampaignDifficulty::Rat; rank <= CampaignDifficulty::Wolf; ++rank) {
        auto first = Recruit(s, 12, false, rank, 4, 0);
        ensure_equals(first.recruits, CampaignDifficulty::kRegularExtraCap);
        ensure_equals(Recruit(s, 12, true, rank, 4, 0).recruits,
                      rank >= CampaignDifficulty::BigDog ? 1 : CampaignDifficulty::kBossExtraCap);
        auto reserved = Recruit(s, 12, false, rank, 4, first.recruits);
        ensure_equals(reserved.remaining, first.remaining);
        s.humans = 64;
        s.bots = 16;
        ensure_equals(Recruit(s, 12, false, rank, 4, 0).remaining, first.remaining);
    }
    s.SetRates(DirectorRates::Pack(4, 4, 4, 4, 0, 0, 4));
    ensure_equals("disabled recruitment preserves money for upgrades", Recruit(s, 1, false, 0, 8, 0).remaining, Credits(s));
    ensure_equals(Recruit(s, 10, false, 0, 8, 0).recruits, 0);
    const auto retained = Recruit(s, 2, false, CampaignDifficulty::Rabbit, 8, 2);
    ensure_equals(retained.recruits, 2);
    ensure_equals(retained.remaining, Credits(s) * 2 - 4 - 5);
}

template<> template<> void campaign_test::test<5>() {
    for (int field = 0; field <= DirectorRates::Archetype; ++field) {
        const int shift = 3 * field;
        int prices = Policy(2, 2).rates & ~(7 << shift);
        for (int i = 0; i < OptionCount; ++i) {
            auto option = Option(i);
            Plan purchase = WithRank(0, i, limits[i]);
            if (Category(option) == field) {
                ensure_equals(Cost(purchase, prices), -1);
                ensure_equals(Buy(100, 1 << i, 77, prices), Plan(0));
            } else {
                ensure_equals(Cost(purchase, prices), Cost(purchase, Policy(2, 2).rates));
            }
        }
        ensure_equals(UnitPrice(1, -1, prices), 1);
        ensure_equals(UnitPrice(5, -1, prices) < 0, field == DirectorRates::Species);
        ensure_equals(UnitPrice(1, 0, prices) < 0, field == DirectorRates::Weapons);
    }
}

template<> template<> void campaign_test::test<6>() {
    for (int rate = 1; rate <= 4; ++rate) {
        int quote = Policy(2, rate).rates;
        ensure(DirectorRates::Valid(quote));
        ensure_equals(Cost(Plan(1) << Shift(Training), quote), 2);
        ensure_equals(UnitPrice(1, 0, quote), 2);
        ensure_equals(UnitPrice(1, 2, quote) - 1, Cost(WithRank(0, Armament, 2), quote));
        ensure_equals(UnitPrice(1, 3, quote) - 1, Cost(WithRank(0, Armament, 3), quote));
        if (rate == 1) continue;
        int slow = Policy(2, rate - 1).rates;
        for (int i = 0; i < OptionCount; ++i) {
            auto p = WithRank(0, i, limits[i]);
            ensure(Cost(p, quote) <= Cost(p, slow));
        }
        ensure(UnitPrice(5, -1, quote) < UnitPrice(5, -1, slow));
        ensure(Crowding(7, rate, 11) < Crowding(7, rate - 1, 11));
    }
}

template<> template<> void campaign_test::test<7>() {
    for (int rate = 1; rate <= 4; ++rate) {
        const int prices = Policy(0, rate).rates;
        for (int credits = 0; credits <= 60; ++credits) {
            for (int seed = 0; seed < 24; ++seed) {
                auto p = Buy(credits, AllOptions, seed, prices, Insane);
                const int paid = Cost(p, prices);
                ensure(paid >= 0 && paid <= credits);
                ensure_equals(p, Buy(credits, AllOptions, seed, prices, Insane));
                for (int i = 0; i < OptionCount; ++i) {
                    if (i >= Judgment && i < Archetype && Rank(p, Archetype) < Insane) continue;
                    auto next = WithRank(p, i, GetRank(p, i) + 1);
                    ensure(next < 0 || Cost(next, prices) > credits);
                }
                const auto f = Factors(p);
                ensure(f.vitality >= 1 && f.vitality <= 3.65f);
                ensure(f.damage >= 1 && f.damage <= 1.2f);
                ensure(f.ai >= 0 && f.ai <= .06f);
                ensure_equals(f.armor, 1.f);
            }
        }
    }
}

template<> template<> void campaign_test::test<8>() {
    for (int rate = 0; rate <= 4; ++rate) {
        auto s = Policy(2, rate);
        s.humans = 2;
        s.pressure = -0.25f;
        int discounted = Credits(s);
        s.pressure = 0;
        ensure(discounted < Credits(s));
        auto base = Factors(0);
        ensure_equals(base.vitality, 1.f);
        ensure_equals(base.damage, 1.f);
        ensure_equals(base.ai, 0.f);
    }
}

template <>
template <>
void campaign_test::test<12>() {
    const int quote = Policy(0, 2).rates;
    const int promotions = 1 << Archetype;
    const int drills = (1 << Archetype) - (1 << Judgment);
    const int totals[] = {0, 4, 13, 36};
    const int gentle = DirectorRates::Pack(2, 2, 2, 2, 2, 2, 0, 1);
    const auto options = Stock(12, 73, AllOptions, 23, gentle, Insane);
    ensure(std::any_of(options.begin(), options.end(), [](const Offer& o) {
        return o.price == 73 && Rank(o.unit.upgrades, Archetype) == Insane;
    }));
    for (int ceiling = Casual; ceiling <= Insane; ++ceiling) {
        Plan plan = Buy(100, promotions | drills, 17, quote, ceiling);
        ensure_equals(Rank(plan, Archetype), ceiling);
        ensure_equals(Drills(plan) != 0, ceiling == Insane);
        ensure_equals(Constrain(plan, Expert, false), WithRank(0, Archetype, std::min(ceiling, int(Expert))));
        ensure_equals(Constrain(plan, Fixed, false), Plan(0));
        ensure_equals(Buy(100, drills, 17, quote, ceiling), Plan(0));
        plan = Buy(100, promotions, 17, quote, ceiling);
        ensure_equals(Cost(plan, quote), totals[ceiling]);
        ensure_equals(BaseFor(.7f, ceiling), std::min(1.f, ceiling * .5f));
        if (ceiling > Casual)
            ensure_equals(Rank(Buy(totals[ceiling] - 1, promotions, 17, quote, ceiling), Archetype), ceiling - 1);
    }
    ensure_equals(BaseFor(.7f, Fixed), .7f);
    ensure_equals(Buy(100, promotions, 17, quote, Fixed), Plan(0));
    ensure_equals(Buy(100, promotions | drills, 17, Policy(0, 0).rates, Insane), Plan(0));
    ensure_equals(Cost(WithRank(0, Archetype, 3), Policy(0, 4).rates), 18);
    ensure_equals(Cost(WithRank(0, Archetype, 3), Policy(0, 1).rates), 72);
}

template<> template<> void campaign_test::test<9>() {
    const int quote = Policy(0, 1).rates;
    Plan ai = WithRank(WithRank(0, Training, 1), Judgment, 1);
    Plan stats = WithRank(WithRank(0, Endurance, 1), Power, 1);
    ensure_equals(Cost(ai, quote), 4);
    ensure_equals(Cost(stats, quote), 3);
    ensure_equals(Cost(ai | stats, quote), 7);
    ensure_equals(Factors(ai).ai, .012f);
    ensure_equals(Factors(stats).damage, 1.025f);
    ensure(!DirectorRates::Valid(-1));
    ensure(!DirectorRates::Valid(1 << 24));
    for (int i = 0; i <= DirectorRates::Archetype; ++i) ensure(!DirectorRates::Valid(5 << (3 * i)));
    ensure(Shop(2, 4, 1, 20, AllOptions, 5).empty());
    ensure(Shop(2, 4, 1, 0, AllOptions, quote).empty());
}
}
