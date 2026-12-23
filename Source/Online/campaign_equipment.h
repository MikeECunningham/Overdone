// Deterministic encounter equipment plans. Apache-2.0.
#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>

namespace CampaignEquipment {
enum Region { Front = 1, Back = 2, Head = 4, LeftForearm = 8, RightForearm = 16,
              LeftShoulder = 32, RightShoulder = 64, LeftThigh = 128, RightThigh = 256 };
constexpr int kAllRegions = 511;
enum Weapon { Unarmed = 0, Dagger = 1, Sword = 3, Spear = 4 };
struct Plan { int armor_regions = 0; Weapon weapon = Unarmed; };
inline uint32_t Mix(uint32_t value) {
    value ^= value >> 16; value *= 0x7feb352du;
    value ^= value >> 15; value *= 0x846ca68bu;
    return value ^ (value >> 16);
}
inline double Roll(uint32_t seed, uint32_t stream) { return double(Mix(seed ^ Mix(stream + 1))) / 4294967296.0; }
// Cubic onset, followed by a logarithmically slowing approach to saturation.
inline double Ease(double amount, double delay, double softness) {
    const double x = std::max(0.0, amount - delay);
    const double log = std::log1p(x * x * x);
    return log / (softness + log);
}
inline double ArmoredFraction(double intensity) { return Ease(intensity, 0.30, 0.65); }
// Material quality follows purchased armor ranks. A separate draw per
// slot allows mixed suits without consulting the source of the credits.
inline int ArmorTier(uint32_t seed, unsigned slot, double intensity) {
    const int lowest = slot < 3 ? 2 : 1;  // Wood has no chest, back or head mesh.
    const double strength = .65 * ArmoredFraction(intensity) + .35 * Roll(seed, 60 + slot);
    return std::min(4, lowest + int(strength * (5 - lowest)));
}
// Attach matrices include inverse bind translation but no character scale.
// Retarget offsets around the reference bone anchor, not around model origin.
inline float RetargetAnchor(float position, float reference_bind, float reference_com, float reference_scale,
                            float target_bind, float target_com, float target_scale, float target_model_scale) {
    const float normalized = reference_com + (position - reference_com) / reference_scale;
    return target_com + (target_bind - target_com) * target_model_scale + (normalized - reference_bind) * target_scale;
}
inline float RetargetAnchor(float position, float reference_bind, float reference_com, float reference_scale,
                            float target_bind, float target_com, float target_scale) {
    return RetargetAnchor(position, reference_bind, reference_com, reference_scale, target_bind, target_com, target_scale, target_scale);
}
inline int Pieces(int mask) { int n = 0; for (unsigned bits = unsigned(mask) & kAllRegions; bits; bits &= bits - 1) ++n; return n; }
inline uint32_t ExtraSeed(uint32_t source, uint32_t hotspot, int goal, int slot) {
    return Mix(source ^ Mix(hotspot) ^ Mix(uint32_t(goal) + 17) ^ Mix(uint32_t(slot) + 101));
}
}  // namespace CampaignEquipment
