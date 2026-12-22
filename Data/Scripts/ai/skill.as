// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
//-----------------------------------------------------------------------------
//           Name: ai/skill.as
//    Description: The Insane AI: how good each fighter is. Rolled once per
//                 character, beside its style (ai/mind.as): most are average,
//                 a few are beginners, a few make no mistakes. It scales the
//                 difficulty its own decisions are made with (blocks, dodges,
//                 counters, reaction time), blurs its judgment, and only the
//                 better ones think an exchange, a blade or a dodge through.
//                 Characters the level made very good at blocking stay good.
//                 Settings > Insane AI "Skill differences": 0 = all flawless.
//-----------------------------------------------------------------------------

const float kSkillSense = 0.35f;    // from here on it sees openings and learns what gets blocked
const float kSkillBlades = 0.45f;   // ...counts blows against a blade
const float kSkillExchange = 0.6f;  // ...weighs each exchange
const float kSkillExits = 0.7f;     // ...and picks where a dodge is safe
const float kSkillLowest = 0.3f;    // a beginner's share of the difficulty

float aio_skill = 1.0f;             // 0 beginner .. 1 flawless
float aio_skill_scale = 1.0f;
float aio_skill_roll = -1.0f;       // (kept: the same fighter after a reset)
float aio_test_skill = -1.0f;       // (Tools/aifight "@skill=35")

float AIORollSkill() {
    float r = RangedRandomFloat(0.0f, 1.0f);
    if(r < 0.2f) return RangedRandomFloat(0.0f, 0.3f);
    if(r < 0.65f) return RangedRandomFloat(0.3f, 0.65f);
    if(r < 0.9f) return RangedRandomFloat(0.65f, 0.9f);
    return RangedRandomFloat(0.9f, 1.0f);
}

void AIORefreshSkill() {
    if(aio_on && aio_skill_roll < 0.0f) {
        aio_skill_roll = AIORollSkill();
    }

    float own = max(aio_skill_roll, min(1.0f, (p_block_skill - 0.7f) / 0.3f));  // (0.5 is everyone's: the story raises its best)
    float skill = 1.0f - min(1.0f, AIOCfgFloat("aio_skill_spread", 1.0f)) * (1.0f - own);
    // A paid reading drill closes half the skill gap and guarantees blade
    // judgment. Already exceptional authored opponents retain their edge.
    if((aio_drills & 1) != 0) skill = mix(skill, 1.0f, 0.5f);
    if(aio_test_skill >= 0.0f) skill = aio_test_skill;
    if(aio_test_old || !aio_on) skill = 1.0f;

    if(skill != aio_skill) {
        aio_skill = skill;
        aio_skill_scale = mix(kSkillLowest, 1.0f, aio_skill);
        if(aio_log) AIOLog("skill " + int(aio_skill * 100.0f + 0.5f));
    }
}

// The difficulty this fighter decides with (the game's own, when it has the classic AI)
float AIODifficulty() {
    return aio_on ? game_difficulty * aio_skill_scale : game_difficulty;
}

float AIOMisjudge() {
    return aio_skill >= 1.0f ? 0.0f : RangedRandomFloat(-0.3f, 0.3f) * (1.0f - aio_skill);
}
