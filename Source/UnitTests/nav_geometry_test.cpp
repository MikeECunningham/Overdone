// SPDX-License-Identifier: Apache-2.0
#include <AI/nav_geometry.h>
#include <tut/tut.hpp>

namespace tut {
struct nav_geometry_data {};
using nav_geometry_group = test_group<nav_geometry_data>;
nav_geometry_group nav_geometry_tests("Navigation geometry");
using nav_geometry = nav_geometry_group::object;

template <>
template <>
void nav_geometry::test<1>() {
    set_test_name("Weld preserves triangle order and uses the first referenced vertex");
    const std::vector<float> xyz{0.f, 0.f, 0.f, 1.f, 0.f, 0.f, 0.f, 1.f, 0.f, -0.f, 0.f, 0.f};
    const std::vector<unsigned> one{3, 1, 2};
    ensure(NavGeometry::Weld(xyz, one) == one);
    ensure(NavGeometry::Weld(xyz, {3, 1, 2, 0, 2, 1}) == std::vector<unsigned>({0, 1, 2, 0, 2, 1}));
}

template <>
template <>
void nav_geometry::test<2>() {
    set_test_name("Ignore an empty or malformed collision shape");
    std::vector<float> xyz(9, 0.f);
    ensure(NavGeometry::Weld({}, {}).empty());
    ensure(NavGeometry::Weld(xyz, {0, 1}).empty());
    ensure(NavGeometry::Weld(xyz, {0, 1, 3}).empty());
    xyz[0] = std::numeric_limits<float>::quiet_NaN();
    ensure(NavGeometry::Weld(xyz, {0, 1, 2}).empty());
}
}  // namespace tut
