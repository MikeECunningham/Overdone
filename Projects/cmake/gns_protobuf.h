// GNS 1.4.0 names the removed protobuf integer alias in RecvPackedAcks.
// Include this only in the GNS target, including when using a local SDK.
#pragma once

#include <cstdint>

namespace google::protobuf {
using uint32 = std::uint32_t;
}
