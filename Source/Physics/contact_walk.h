// SPDX-License-Identifier: Apache-2.0
#pragma once

namespace ContactWalk {
// Bullet removes a manifold by moving the last one into its slot. Scripts may
// do that from either side of a collision. Never read the old pair again
// without looking it up in the live dispatcher first.
template <class Count, class Get, class Visit>
void Pairs(Count count, Get get, Visit visit) {
    int i = 0;
    for (int remaining = count(); remaining > 0 && i < count(); --remaining) {
        const auto pair = get(i);
        auto present = [&]() { return i < count() && get(i) == pair; };
        visit(pair, present);
        if (present()) ++i;
    }
}
}  // namespace ContactWalk
