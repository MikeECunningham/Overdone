// SPDX-License-Identifier: Apache-2.0
#include <Physics/contact_walk.h>
#include <tut/tut.hpp>
#include <vector>

namespace tut {
struct contact_walk_data {};
typedef test_group<contact_walk_data> contact_walk_group;
contact_walk_group contact_walk_tests("ContactWalk");
typedef contact_walk_group::object contact_walk_test;

template <>
template <>
void contact_walk_test::test<1>() {
    std::vector<int> active{1, 2, 3}, notified;
    ContactWalk::Pairs([&]() { return int(active.size()); },
                       [&](int i) { return active.at(i); },
                       [&](int pair, const auto& present) {
                           notified.push_back(pair);
                           if (pair != 2) {
                               active.front() = active.back();
                               active.pop_back();
                           }
                           if (present()) notified.push_back(-pair);
                       });
    ensure("discard stale second bodies and visit both replacements", notified == std::vector<int>({1, 3, 2, -2}));
}
}  // namespace tut
