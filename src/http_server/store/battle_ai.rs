//! Server-side skill selection used by automatic battles.
//!
//! Each candidate skill is scored by the damage it is expected to deal plus a
//! heuristic value for its secondary effect, both expressed in HP of the pet
//! they affect. The best-scoring skill wins, and ties go to the earlier
//! equipped skill so the choice is deterministic.

use super::battle::{base_damage, skill_effectiveness, stab_multiplier};
use crate::http_server::models::{
    BattlePetState, BattleStat, EffectTarget, PetSkillDetail, SkillCategory, SkillEffect,
    SkillEffectKind, StatStages, StatusCondition,
};

/// Mean of the 85%..=100% damage roll.
const AVERAGE_DAMAGE_ROLL: f64 = 0.925;
/// Expected multiplier from the 6.25% chance of a 1.5x critical hit.
const EXPECTED_CRIT_MULTIPLIER: f64 = 1.0 + 0.0625 * 0.5;
/// Value of one stat stage, as a fraction of the affected pet's max HP.
const STAGE_VALUE: f64 = 0.06;
/// Buffs and debuffs stop being worth using once a stage reaches this magnitude.
const USEFUL_STAGE_LIMIT: i32 = 2;

/// Picks the skill `actor` should use against `target`, or `None` when it has no equipped skills.
pub(super) fn choose_battle_skill<'a>(
    actor: &'a BattlePetState,
    target: &BattlePetState,
) -> Option<&'a PetSkillDetail> {
    let mut best: Option<(&PetSkillDetail, f64)> = None;
    for skill in &actor.equipped_skills {
        let score = score_skill(actor, target, skill);
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((skill, score));
        }
    }
    best.map(|(skill, _)| skill)
}

fn score_skill(actor: &BattlePetState, target: &BattlePetState, detail: &PetSkillDetail) -> f64 {
    let skill = &detail.skill;
    let hit_chance = f64::from(skill.accuracy.clamp(1, 100)) / 100.0;
    let mut score = 0.0;

    if !matches!(skill.category_value(), Some(SkillCategory::Status)) {
        let skill_element = skill.element_type();
        let effectiveness = skill_effectiveness(skill_element.as_ref(), target);
        if effectiveness > 0.0 {
            let expected_damage = (base_damage(actor, target, skill)
                * effectiveness
                * stab_multiplier(actor, skill_element.as_ref())
                * AVERAGE_DAMAGE_ROLL
                * EXPECTED_CRIT_MULTIPLIER)
                .floor()
                .max(1.0);
            // Damage beyond the target's remaining HP is wasted.
            score += hit_chance * expected_damage.min(f64::from(target.current_hp));
        }
    }

    if let Some(effect) = skill.parsed_effect() {
        let chance = f64::from(effect.chance.clamp(1, 100)) / 100.0;
        // Effects matter less as the battle nears its end.
        let remaining = f64::from(target.current_hp) / f64::from(target.max_hp.max(1));
        score += hit_chance * chance * remaining * effect_value(actor, target, &effect);
    }

    score
}

/// Heuristic worth of a skill's secondary effect. Negative when it hurts the user.
fn effect_value(actor: &BattlePetState, target: &BattlePetState, effect: &SkillEffect) -> f64 {
    let (affected, is_self) = match effect.target {
        EffectTarget::SelfTarget => (actor, true),
        EffectTarget::Opponent => (target, false),
    };

    match &effect.effect {
        SkillEffectKind::InflictStatus { status } => {
            if affected.status.is_some() {
                return 0.0;
            }
            let value = status_weight(*status) * f64::from(affected.max_hp);
            if is_self { -value } else { value }
        }
        SkillEffectKind::ModifyStage { stat, stages } => {
            let beneficial = is_self == (*stages > 0);
            let magnitude = STAGE_VALUE * f64::from(stages.abs()) * f64::from(affected.max_hp);
            if !beneficial {
                return -magnitude;
            }
            let stage = stage_of(&affected.stages, *stat);
            let progress = if is_self { stage } else { -stage };
            if progress >= USEFUL_STAGE_LIMIT {
                0.0
            } else {
                magnitude
            }
        }
        SkillEffectKind::ClearStatus => affected.status.map_or(0.0, |status| {
            status_weight(status) * f64::from(affected.max_hp)
        }),
    }
}

/// How much a status condition costs its bearer, as a fraction of its max HP.
fn status_weight(status: StatusCondition) -> f64 {
    match status {
        StatusCondition::Poison | StatusCondition::Freeze => 0.20,
        StatusCondition::Burn | StatusCondition::Paralysis => 0.15,
    }
}

fn stage_of(stages: &StatStages, stat: BattleStat) -> i32 {
    match stat {
        BattleStat::Attack => stages.attack,
        BattleStat::Defense => stages.defense,
        BattleStat::SpecialAttack => stages.spatk,
        BattleStat::SpecialDefense => stages.spdef,
        BattleStat::Speed => stages.speed,
    }
}

#[cfg(test)]
mod tests {
    use super::choose_battle_skill;
    use crate::http_server::models::{
        BattlePetState, BattleStats, PetSkillDetail, Skill, StatStages, StatusCondition,
    };

    fn skill(
        id: &str,
        category: &str,
        element: &str,
        power: i32,
        effect: Option<&str>,
    ) -> PetSkillDetail {
        PetSkillDetail {
            pet_id: "pet".to_string(),
            skill_id: id.to_string(),
            learned_at_level: 1,
            is_equipped: true,
            skill: Skill {
                id: id.to_string(),
                name: id.to_string(),
                category: category.to_string(),
                element: element.to_string(),
                power,
                accuracy: 100,
                effect: effect.map(str::to_string),
                description: String::new(),
            },
        }
    }

    fn pet(element: &str, skills: Vec<PetSkillDetail>) -> BattlePetState {
        BattlePetState {
            pet_id: element.to_string(),
            name: element.to_string(),
            species_name: element.to_string(),
            species_template_id: format!("{element}_001"),
            element: element.to_string(),
            level: 20,
            owner_id: None,
            current_hp: 100,
            max_hp: 100,
            status: None,
            stats: BattleStats {
                hp: 100,
                attack: 50,
                defense: 50,
                spatk: 50,
                spdef: 50,
                speed: 50,
            },
            stages: StatStages::default(),
            equipped_skills: skills,
        }
    }

    const GUARD: &str = r#"{"target":"SelfTarget","chance":100,"effect":{"kind":"modify_stage","stat":"Defense","stages":1}}"#;
    const BURN: &str =
        r#"{"target":"Opponent","chance":100,"effect":{"kind":"inflict_status","status":"Burn"}}"#;

    #[test]
    fn prefers_super_effective_damage() {
        let actor = pet(
            "fire",
            vec![
                skill("normal_hit", "physical", "normal", 60, None),
                skill("fire_hit", "physical", "fire", 60, None),
            ],
        );
        let target = pet("grass", Vec::new());

        assert_eq!(
            choose_battle_skill(&actor, &target).unwrap().skill_id,
            "fire_hit"
        );
    }

    #[test]
    fn avoids_moves_that_have_no_effect() {
        let actor = pet(
            "electric",
            vec![
                skill("electric_hit", "special", "electric", 90, None),
                skill("normal_hit", "physical", "normal", 30, None),
            ],
        );
        let target = pet("ground", Vec::new());

        assert_eq!(
            choose_battle_skill(&actor, &target).unwrap().skill_id,
            "normal_hit"
        );
    }

    #[test]
    fn finishes_a_nearly_defeated_target_instead_of_buffing() {
        let actor = pet(
            "normal",
            vec![
                skill("guard", "status", "normal", 0, Some(GUARD)),
                skill("tackle", "physical", "normal", 40, None),
            ],
        );
        let mut target = pet("normal", Vec::new());
        target.current_hp = 3;

        assert_eq!(
            choose_battle_skill(&actor, &target).unwrap().skill_id,
            "tackle"
        );
    }

    #[test]
    fn opens_with_a_status_move_when_it_has_no_damaging_option() {
        let actor = pet(
            "fire",
            vec![skill("scorch", "status", "fire", 0, Some(BURN))],
        );
        let target = pet("normal", Vec::new());
        assert_eq!(
            choose_battle_skill(&actor, &target).unwrap().skill_id,
            "scorch"
        );
    }

    #[test]
    fn does_not_reapply_a_status_the_target_already_has() {
        let actor = pet(
            "fire",
            vec![
                skill("scorch", "status", "fire", 0, Some(BURN)),
                skill("tackle", "physical", "normal", 40, None),
            ],
        );
        let mut target = pet("normal", Vec::new());
        target.status = Some(StatusCondition::Poison);

        assert_eq!(
            choose_battle_skill(&actor, &target).unwrap().skill_id,
            "tackle"
        );
    }

    #[test]
    fn stops_stacking_a_buff_after_two_stages() {
        let actor_skills = vec![
            skill("guard", "status", "normal", 0, Some(GUARD)),
            skill("weak_hit", "physical", "normal", 5, None),
        ];
        let mut actor = pet("normal", actor_skills);
        let target = pet("normal", Vec::new());
        assert_eq!(
            choose_battle_skill(&actor, &target).unwrap().skill_id,
            "guard"
        );

        actor.stages.defense = 2;
        assert_eq!(
            choose_battle_skill(&actor, &target).unwrap().skill_id,
            "weak_hit"
        );
    }

    #[test]
    fn returns_none_without_equipped_skills() {
        let actor = pet("normal", Vec::new());
        let target = pet("normal", Vec::new());
        assert!(choose_battle_skill(&actor, &target).is_none());
    }
}
