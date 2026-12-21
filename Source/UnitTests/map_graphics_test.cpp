#include <Graphics/cluster_lookup.h>
#include <Graphics/heightmap_samples.h>
#include <Graphics/texture_extent.h>
#include <Internal/level_object_ids.h>
#include <tut/tut.hpp>

namespace tut {
struct map_graphics_data {};
typedef test_group<map_graphics_data> map_graphics_group;
map_graphics_group map_graphics_tests("MapGraphics");
typedef map_graphics_group::object map_graphics_test;

template <>
template <>
void map_graphics_test::test<1>() {
    set_test_name("Overfull clusters keep the newest entries without shifting the next cell");
    struct Entry {
        uint32_t next;
        uint16_t item;
    };
    std::vector<Entry> entries(1);
    for (uint16_t i = 1; i <= 310; ++i) {
        entries.push_back({i - 1u, i});
    }
    std::vector<unsigned int> packed;
    ensure_equals(ClusterLookup::Append(310, entries, packed), 255u << 24);
    ensure_equals(packed.front(), 310u);
    ensure_equals(packed.back(), 56u);
    ensure_equals(ClusterLookup::Append(1, entries, packed), (1u << 24) | 255u);
    ensure_equals(packed.back(), 1u);
    ensure_equals(ClusterLookup::Append(0, entries, packed), 256u);
}

template <>
template <>
void map_graphics_test::test<2>() {
    set_test_name("Only unambiguous elevation channels are folded into a heightmap");
    uint16_t rgba[] = {0, 0, 0, 1, 12345, 12345, 12345, 0, 65535, 65535, 65535, 9};
    ensure(HeightmapSamples::CompactGray(rgba, 3, 4));
    ensure_equals(rgba[1], 12345);
    ensure_equals(rgba[2], 65535);
    uint16_t gray_alpha[] = {9, 0, 11, 9};
    ensure(HeightmapSamples::CompactGray(gray_alpha, 2, 2));
    ensure_equals(gray_alpha[1], 11);
    uint16_t rgb[] = {1, 1, 1, 2, 3, 2};
    ensure(!HeightmapSamples::CompactGray(rgb, 2, 3));
}

template <>
template <>
void map_graphics_test::test<3>() {
    set_test_name("Legacy level IDs and forward links are repaired together");
    ensure(!LevelObjectIDs::IsDense(-2));
    ensure(LevelObjectIDs::IsDense(0));
    ensure(LevelObjectIDs::IsDense((1 << 23) - 1));
    ensure(!LevelObjectIDs::IsDense(1 << 23));
    TiXmlDocument doc;
    doc.Parse(
        "<Level><ActorObjects><Group id='1'><Hotspot id='-17'>"
        "<Connection id='2147483647'/><Connection id='-1'/></Hotspot></Group>"
        "<Actor id='3' obj_id='-17'/></ActorObjects><EnvObjects>"
        "<Object id='2147483647' other_object_id='-17' bone_id='-17'/></EnvObjects>"
        "<Unrelated id='-17'/></Level>");
    auto* root = doc.RootElement();
    ensure(root != nullptr);
    auto* actors = root->FirstChildElement();
    ensure_equals(LevelObjectIDs::Repair(actors), size_t(2));
    auto* spot = actors->FirstChildElement()->FirstChildElement();
    auto* object = actors->NextSiblingElement()->FirstChildElement();
    ensure_equals(std::string(spot->Attribute("id")), std::string("2"));
    ensure_equals(std::string(object->Attribute("id")), std::string("4"));
    ensure_equals(std::string(spot->FirstChildElement()->Attribute("id")), std::string("4"));
    ensure_equals(std::string(spot->LastChild()->ToElement()->Attribute("id")), std::string("-1"));
    ensure_equals(std::string(object->Attribute("other_object_id")), std::string("2"));
    ensure_equals(std::string(object->Attribute("bone_id")), std::string("-17"));
    ensure_equals(std::string(root->LastChild()->ToElement()->Attribute("id")), std::string("-17"));
    ensure_equals(LevelObjectIDs::Repair(actors), size_t(0));
}

template <>
template <>
void map_graphics_test::test<4>() {
    set_test_name("Low texture quality preserves tiny maps and the last available mip");
    ensure_equals(ReducedTextureExtent(1, 3, 1), 1);
    ensure_equals(ReducedTextureExtent(2, 3, 6), 1);
    ensure_equals(ReducedTextureExtent(32, 3, 6), 4);
    ensure_equals(ReducedTextureExtent(32, 3, 2), 16);
    ensure_equals(ReducedTextureExtent(25, 1, 5), 12);
}
}  // namespace tut
