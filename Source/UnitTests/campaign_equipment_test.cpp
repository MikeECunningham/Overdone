#include <Online/campaign_equipment.h>
#include <Online/armor_protection.h>
#include <Online/director_shop.h>
#include <tut/tut.hpp>

namespace tut {
struct campaign_equipment_data {};
typedef test_group<campaign_equipment_data> campaign_equipment_group;
campaign_equipment_group campaign_equipment_tests("CampaignEquipment");
typedef campaign_equipment_group::object equipment_test;

template<> template<> void equipment_test::test<1>() {
    using namespace CampaignEquipment;
    ensure_equals(ArmoredFraction(0.3), 0.0);
    ensure("delayed onset is cubic", ArmoredFraction(0.32) / ArmoredFraction(0.31) > 7.9);
    ensure("armor approaches full coverage slowly", ArmoredFraction(1000) > ArmoredFraction(3) && ArmoredFraction(1000) < 1);
    ensure("late marginal growth falls away", ArmoredFraction(10) - ArmoredFraction(9) < ArmoredFraction(3) - ArmoredFraction(2));
    for (uint32_t seed = 0; seed < 5000; ++seed) {
        int previous = 0;
        for (int rank = 0; rank <= DifficultyDirector::limits[DifficultyDirector::Protection]; ++rank) {
            auto plan = DifficultyDirector::Plan(rank) << DifficultyDirector::Shift(DifficultyDirector::Protection);
            int mask = DifficultyDirector::Equipment(plan, seed, 0).armor_regions;
            ensure("buying a piece never removes an earlier piece", (mask & previous) == previous);
            ensure_equals("one physical region per purchased rank", Pieces(mask), rank);
            ensure_equals(mask & ~kAllRegions, 0);
            previous = mask;
        }
    }
}

template<> template<> void equipment_test::test<2>() {
    using namespace DifficultyDirector;
    const int budget = 9;
    for (int rate = 0; rate <= 4; ++rate) {
        int prices = DirectorRates::Pack(0, 0, rate, 0, 0, 0);
        for (uint32_t seed = 0; seed < 512; ++seed) {
            const auto plan = Buy(budget, 1 << Protection, seed, prices);
            const int reserved = int(seed);
            const int mask = Equipment(plan, seed, reserved).armor_regions;
            ensure_equals("authored slots cannot be double booked", mask & reserved, 0);
            ensure_equals(CampaignEquipment::Pieces(mask),
                          std::min(Rank(plan, Protection), 9 - CampaignEquipment::Pieces(reserved)));
            ensure(Cost(plan, prices) <= budget);
            if (!rate) ensure_equals(mask, 0);
        }
    }
}

template<> template<> void equipment_test::test<3>() {
    using namespace DifficultyDirector;
    for (int rate = 0; rate <= 4; ++rate) {
        int prices = DirectorRates::Pack(0, 0, 0, rate, 2, 2);
        bool saw_wolf = false, saw_weapon = false;
        for (const auto& offer : Stock(20, 100, 1 << Armament, 423, prices)) {
            const auto& unit = offer.unit;
            bool armed = unit.weapon >= 0 || Rank(unit.upgrades, Armament) != 0;
            saw_weapon |= armed;
            saw_wolf |= unit.kind == 5;
            ensure("wolves never receive weapons", !armed || unit.kind != 5);
            ensure("one weapon per offer", unit.weapon < 0 || Rank(unit.upgrades, Armament) == 0);
        }
        ensure(saw_wolf);
        ensure_equals("weapon purchases follow the weapon rate alone", saw_weapon, rate != 0);
    }
}

template<> template<> void equipment_test::test<4>() {
    using namespace DifficultyDirector;
    for (int tier = 1; tier <= limits[Armament]; ++tier) {
        int previous = 100;
        for (int rate = 1; rate <= 4; ++rate) {
            const int prices = DirectorRates::Pack(0, 0, 0, rate, 0, 0);
            const int cost = Cost(Plan(tier) << Shift(Armament), prices);
            const int item = tier == 1 ? 0 : tier;
            ensure_equals("same price in a wave and a campaign", UnitPrice(1, item, prices) - 1, cost);
            ensure(cost > 0 && cost <= previous);
            const auto affordable = Buy(cost, 1 << Armament, 31, prices);
            ensure_equals(Rank(affordable, Armament), tier);
            ensure_equals(Rank(Buy(cost - 1, 1 << Armament, 31, prices), Armament), tier - 1);
            previous = cost;
        }
    }
}

template<> template<> void equipment_test::test<5>() {
    using namespace CampaignEquipment;
    const auto original = ExtraSeed(363, 14, 2, 1);
    ensure_equals("retry identities do not depend on newly allocated clone object IDs", ExtraSeed(363, 14, 2, 1), original);
    ensure("distinct wave slots receive distinct identities", ExtraSeed(363, 14, 2, 2) != original);
    ensure("different encounters don't repeat a wave plan", ExtraSeed(363, 14, 4, 1) != original);
    using namespace DifficultyDirector;
    for (int rank = 0; rank <= limits[Protection]; ++rank) {
        const auto plan = DifficultyDirector::Plan(rank) << Shift(Protection);
        ensure_equals("armor stays physical", Factors(plan).armor, 1.0f);
        ensure_equals(Pieces(Equipment(plan, original, 0).armor_regions), rank);
    }
}
template<> template<> void equipment_test::test<6>() {
    using CampaignEquipment::RetargetAnchor;
    ensure("reference fit is unchanged even with a distinct physical COM",std::fabs(RetargetAnchor(.531875f,.535144f,.6f,1.12f,.535144f,.6f,1.12f)-.531875f)<1e-6f);
    const float shifted=RetargetAnchor(.531875f,.535144f,.535144f,1.12f,.618965f,.65f,.9f);
    ensure("scale is applied around physical inverse-bind COM",std::fabs(shifted-(.65f+(.618965f+(.531875f-.535144f)/1.12f-.65f)*.9f))<1e-6f);
    ensure("canonical Turner 1x appearance is unchanged",std::fabs(RetargetAnchor(.626611f,.535144f,.535144f,1,.535144f,.6f,1)-.626611f)<1e-6f);
    const float twice=RetargetAnchor(.626611f,.535144f,.535144f,1,.535144f,.6f,2);
    ensure("animated bone plus attachment produces the doubled point",std::fabs(.6f+twice-2*.626611f)<1e-6f);
    const float wolf=RetargetAnchor(.7f,.5f,.55f,1,.6f,.65f,1.8f,1.8f/1.3f);
    ensure("model-scaled skeleton and character-scaled gear offsets stay separate",std::fabs((1.8f/1.3f-1)*.65f+wolf-(.6f*1.8f/1.3f+(.7f-.5f)*1.8f))<1e-6f);
}
template<> template<> void equipment_test::test<7>() {
    using namespace ArmorProtection;
    ensure_equals(MaterialTier("Data/Objects/Gear/rabbit_gear/large_wood_plate.xml"), int(Wood));
    ensure_equals(MaterialTier("Data/Objects/therium/chitinarmour/armchunk.xml"), int(Chitin));
    ensure_equals(MaterialTier("Data/Objects/Gear/dog_armor/dog_armor_helmet.xml"), int(Dog));
    ensure_equals(MaterialTier("Data/Objects/therium/Gear/dog_armour_grey/dog_armor_helmet.xml"), int(Grey));
    Coverage pieces{};
    ensure_equals(Rating(pieces), 0.f);
    pieces[3] = Wood;
    const float wrist = Rating(pieces);
    pieces[3] = Chitin;
    ensure("chitin guards protect more than wood", Rating(pieces) > wrist);
    pieces[3] = Dog;
    const float plate = Rating(pieces);
    pieces[3] = 0;
    pieces[2] = Dog;
    const float helmet = Rating(pieces);
    ensure("vitals carry greater weight than extremities", helmet > plate);
    pieces[3] = Dog;
    ensure("worn ratings add across regions", std::fabs(Rating(pieces) - (helmet + plate)) < .00001f);
    ensure("weighted damage remains positive with a full suit", 1.f / (1.f + Rating({{3,3,3,3,3,3,3,3,3}})) > 0.f);
    Coverage chitin_chest{}, dog_chest{}, dog_shoulder{};
    chitin_chest[0] = Chitin; dog_chest[0] = Dog; dog_shoulder[5] = Dog;
    ensure("material strengths overlap across body importance", Rating(dog_shoulder) < Rating(chitin_chest) && Rating(chitin_chest) < Rating(dog_chest));
    ensure("grey improves the same slot", Rating({{0,0,0,Grey,0,0,0,0,0}}) > plate);
}

template<> template<> void equipment_test::test<8>() {
    using namespace ArmorProtection;
    for (unsigned slot = 0; slot < 9; ++slot) {
        const int minimum = HasWoodenGuard(slot) ? Wood : Chitin;
        unsigned observed = 0;
        for (unsigned seed = 0; seed < 128; ++seed) {
            int previous = minimum;
            for (double intensity : {0.0, 0.5, 1.0, 1.5, 2.5, 4.0}) {
                const int tier = CampaignEquipment::ArmorTier(seed, slot, intensity);
                ensure("increasing armor ranks keeps or upgrades the material", previous <= tier && tier <= Grey);
                observed |= 1u << tier;
                previous = tier;
            }
        }
        for (int tier = minimum; tier <= Grey; ++tier)
            ensure("every supported material can be selected for this slot", (observed & (1u << tier)) != 0);
    }
}
}
