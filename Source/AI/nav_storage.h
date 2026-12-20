// SPDX-License-Identifier: Apache-2.0
#pragma once

// Explicit editor exports use the map author's paths. Runtime data can
// only be read and written in this installation's private cache.
enum class NavStorage { Authored, Play, Terrain };
