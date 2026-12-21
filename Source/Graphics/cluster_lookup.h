#pragma once

#include <cstdint>
#include <vector>

namespace ClusterLookup {
// The shader uses the low 24 bits for the list offset and the high eight
// for its length. Lists are newest first. Overflow in one cell must never
// change another cell's offset or turn 256 contributions into zero.
template <class Entry>
uint32_t Append(uint32_t index, const std::vector<Entry>& entries, std::vector<unsigned int>& items) {
    constexpr uint32_t offset_bits = 24;
    constexpr uint32_t max_count = (1u << (32 - offset_bits)) - 1;
    if (items.size() >= (1u << offset_bits)) {
        return 0;
    }
    const auto offset = static_cast<uint32_t>(items.size());
    uint32_t count = 0;
    while (index != 0 && count < max_count) {
        const auto& data = entries[index];
        items.push_back(data.item);
        ++count;
        index = data.next;
    }
    return offset | (count << offset_bits);
}
}  // namespace ClusterLookup
