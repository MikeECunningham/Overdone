// SPDX-License-Identifier: Apache-2.0
// Shared by idle co-op controllers. Evaluate what the actor is actually
// carrying, including unpurchased weapons. Combat has its own priorities.
int CompanionWeaponGrade(ItemObject@ item) {
    if(item.GetType() != _weapon) return 0;
    string label = item.GetLabel();
    if(label == "scabbard" || label == "arrow") return 0;
    if(label == "spear") return 6;
    if(label == "big_sword") return 5;
    if(label == "rapier" || label == "sword")
        return item.GetMass() < 0.4f ? 1 : 4; // the short stick uses the sword label
    if(label == "staff") return 3;
    if(label == "knife") return item.GetMass() >= 1.0f ? 3 : 2;
    // Several stock assets lack a label. The two dog hammers even have
    // the same filename, but only the one marked "spear" has attacks.
    if(label == "") {
        string asset = Online_ObjectFile(item.GetID());
        // Use relative names here. The asset scanner preloads every
        // quoted data path, even a directory used in a string test.
        int root = asset.findFirst("/Items/");
        if(root >= 0) asset = asset.substr(root+7);
        if(asset == "Bastard.xml") return 5;
        if(asset == "DogWeapons/DogHammer.xml" ||
           asset == "DogWeapons/RabbitCatcher.xml" ||
           asset == "cat_weapons/cat_rapier_scabbard.xml" ||
           asset.findFirst("gear/dogtools/") == 0 ||
           asset.findFirst("macuahuitl_") == 0) return 0;
    }
    // Unknown modded weapons can still be used.
    return item.GetNumHands() == 2 ? 3 : 2;
}

int CompanionSlotGrade(int id) {
    return ItemExists(id) ? CompanionWeaponGrade(ReadItemID(id)) : 0;
}

// The result is the next action. Re-evaluate after each real sheathing
// animation and again at pickup. No weapon is discarded to free a hand.
const int kGearSkip = -2, kGearTake = -1;
class CompanionHands {
    int main, other, freeHands, freeHips, grade, otherGrade;
    bool storeMain, storeOther, holdingMain, holdingOther;

    void Read(int primary, int first, int second, bool leftHipFree, bool rightHipFree) {
        main = primary;
        other = 1 - primary;
        freeHips = (leftHipFree ? 1 : 0) + (rightHipFree ? 1 : 0);
        freeHands = 2;
        grade = otherGrade = 0;
        storeMain = storeOther = false;
        holdingMain = ItemExists(first);
        holdingOther = ItemExists(second);
        if(holdingOther) {
            ItemObject@ held = ReadItemID(second);
            otherGrade = CompanionWeaponGrade(held);
            freeHands -= held.GetNumHands();
            storeOther = freeHips > 0 && otherGrade > 0 && held.HasSheatheAttachment();
        }
        if(holdingMain) {
            ItemObject@ held = ReadItemID(first);
            grade = CompanionWeaponGrade(held);
            freeHands -= held.GetNumHands();
            storeMain = freeHips > 0 && grade > 0 && held.HasSheatheAttachment();
        }
    }

    int Plan(int hands, int strength) const {
        if(strength <= 0 || hands < 1 || hands > 2) return kGearSkip;
        if(hands == 2) {
            if(freeHands == 2) return kGearTake;
            if(strength <= max(grade,otherGrade) || (holdingMain && !storeMain) ||
               (holdingOther && !storeOther) || (holdingMain && holdingOther && freeHips<2))
                return kGearSkip;
            return storeOther ? other : storeMain ? main : kGearSkip;
        }
        if(storeMain && strength > grade && (freeHands>0 || otherGrade >= grade))
            return main;
        if(freeHands > 0) return kGearTake;
        if(storeOther) return other;
        if(storeMain && strength >= grade) return main;
        return kGearSkip;
    }

    // Lower is better. Prefer arming an unarmed ally to filling a spare
    // slot. Distance breaks ties between similar opportunities. The square
    // keeps the bid in the distance units used by the shared allocator.
    float Bid(float distance2, int strength) const {
        float cost = (freeHands == 2 ? 0.0f : 7.0f) + (6-strength)*1.8f + sqrt(distance2)*0.30f;
        return cost*cost;
    }
}
