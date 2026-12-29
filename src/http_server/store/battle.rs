use super::{
    DbStore,
    battle_ai::choose_battle_skill,
    queries::{
        add_pet_coins_locked, apply_experience_gain_capped, get_battle_locked,
        get_pet_by_id_locked, get_species_template_locked, insert_battle_locked,
        list_pet_skills_locked, parse_battle_state, remaining_cooldown_seconds,
        sync_pet_skills_locked, update_battle_locked, update_pet_locked,
    },
};
use crate::http_server::models::{
    AutoBattleResponse, AutoBattleStopReason, Battle, BattleError, BattlePetState,
    BattleRuntimeState, BattleStat, BattleTurnEvent, BattleTurnLog, BattleView, EffectTarget,
    ElementType, Pet, PetSkillDetail, Skill, SkillCategory, SkillEffectKind, StatStages,
    StatusCondition,
};
use rand::Rng;
use rusqlite::Connection;

impl DbStore {
    pub async fn create_battle(
        &self,
        challenger_pet_id: &str,
        defender_pet_id: &str,
    ) -> Result<BattleView, BattleError> {
        if challenger_pet_id == defender_pet_id {
            return Err(BattleError::SamePet);
        }

        let conn = self.conn.lock().await;
        let now = chrono::Utc::now();
        let now_rfc3339 = now.to_rfc3339();

        let mut challenger = get_pet_by_id_locked(&conn, challenger_pet_id)
            .map_err(|_| BattleError::PetNotFound)?
            .ok_or(BattleError::PetNotFound)?
            .with_decay()
            .with_daily_reset(now);
        let mut defender = get_pet_by_id_locked(&conn, defender_pet_id)
            .map_err(|_| BattleError::PetNotFound)?
            .ok_or(BattleError::PetNotFound)?
            .with_decay()
            .with_daily_reset(now);

        validate_battle_pet_ready(&challenger)?;
        validate_battle_pet_ready(&defender)?;

        let level_difference = (challenger.level - defender.level).abs();
        if level_difference > 15 {
            return Err(BattleError::LevelDifferenceTooHigh {
                difference: level_difference,
                limit: 15,
            });
        }

        let challenger_skills =
            sync_pet_skills_locked(&conn, &challenger).map_err(|_| BattleError::Persistence)?;
        let defender_skills =
            sync_pet_skills_locked(&conn, &defender).map_err(|_| BattleError::Persistence)?;
        if challenger_skills.iter().all(|skill| !skill.is_equipped) {
            return Err(BattleError::NoEquippedSkills {
                pet_id: challenger.id.clone(),
            });
        }
        if defender_skills.iter().all(|skill| !skill.is_equipped) {
            return Err(BattleError::NoEquippedSkills {
                pet_id: defender.id.clone(),
            });
        }

        challenger.last_battle_at = Some(now_rfc3339.clone());
        defender.last_battle_at = Some(now_rfc3339.clone());
        update_pet_locked(&conn, &challenger).map_err(|_| BattleError::Persistence)?;
        update_pet_locked(&conn, &defender).map_err(|_| BattleError::Persistence)?;

        let challenger_state = build_battle_pet_state_locked(&conn, &challenger)
            .map_err(|_| BattleError::Persistence)?;
        let defender_state = build_battle_pet_state_locked(&conn, &defender)
            .map_err(|_| BattleError::Persistence)?;

        let battle = Battle {
            id: uuid::Uuid::new_v4().to_string(),
            challenger_pet_id: challenger.id.clone(),
            defender_pet_id: defender.id.clone(),
            winner_pet_id: None,
            started_at: now_rfc3339.clone(),
            ended_at: None,
            battle_log: None,
        };

        let state = BattleRuntimeState {
            turn: 1,
            challenger: challenger_state,
            defender: defender_state,
            turns: Vec::new(),
            is_finished: false,
            winner_pet_id: None,
        };

        insert_battle_locked(&conn, &battle, &state).map_err(|_| BattleError::Persistence)?;

        Ok(BattleView { battle, state })
    }

    pub async fn get_battle(&self, battle_id: &str) -> Option<BattleView> {
        let conn = self.conn.lock().await;
        let battle = get_battle_locked(&conn, battle_id).ok()??;
        let state = parse_battle_state(battle.battle_log.as_deref()?).ok()?;
        Some(BattleView { battle, state })
    }

    pub async fn resolve_battle_turn(
        &self,
        battle_id: &str,
        challenger_skill_id: &str,
        defender_skill_id: &str,
    ) -> Result<BattleView, BattleError> {
        let conn = self.conn.lock().await;
        let (mut battle, mut state) = load_active_battle_locked(&conn, battle_id)?;

        let challenger_skill = state
            .challenger
            .equipped_skills
            .iter()
            .find(|skill| skill.skill_id == challenger_skill_id)
            .cloned()
            .ok_or_else(|| BattleError::InvalidSkillSelection {
                pet_id: state.challenger.pet_id.clone(),
                skill_id: challenger_skill_id.to_string(),
            })?;
        let defender_skill = state
            .defender
            .equipped_skills
            .iter()
            .find(|skill| skill.skill_id == defender_skill_id)
            .cloned()
            .ok_or_else(|| BattleError::InvalidSkillSelection {
                pet_id: state.defender.pet_id.clone(),
                skill_id: defender_skill_id.to_string(),
            })?;

        let mut rng = rand::rng();
        resolve_battle_turn_state(&mut state, &challenger_skill, &defender_skill, &mut rng);

        persist_battle_progress_locked(&conn, &mut battle, &state)?;
        Ok(BattleView { battle, state })
    }

    /// Plays a battle forward with server-side skill selection for both pets,
    /// stopping when it finishes, stalls, or `max_turns` turns have been played.
    pub async fn auto_resolve_battle(
        &self,
        battle_id: &str,
        max_turns: u32,
    ) -> Result<AutoBattleResponse, BattleError> {
        let conn = self.conn.lock().await;
        let (mut battle, mut state) = load_active_battle_locked(&conn, battle_id)?;

        let mut rng = rand::rng();
        let mut turns_played = 0;
        let stop_reason = loop {
            if state.is_finished {
                break AutoBattleStopReason::Finished;
            }
            // Only end-of-turn status damage can leave both pets fainted, and the
            // turn resolver has no rule to pick a winner in that case.
            if state.challenger.current_hp == 0 && state.defender.current_hp == 0 {
                break AutoBattleStopReason::Stalemate;
            }
            if turns_played >= max_turns {
                break AutoBattleStopReason::TurnLimit;
            }

            let challenger_skill = choose_battle_skill(&state.challenger, &state.defender)
                .cloned()
                .ok_or_else(|| BattleError::NoEquippedSkills {
                    pet_id: state.challenger.pet_id.clone(),
                })?;
            let defender_skill = choose_battle_skill(&state.defender, &state.challenger)
                .cloned()
                .ok_or_else(|| BattleError::NoEquippedSkills {
                    pet_id: state.defender.pet_id.clone(),
                })?;
            resolve_battle_turn_state(&mut state, &challenger_skill, &defender_skill, &mut rng);
            turns_played += 1;
        };

        persist_battle_progress_locked(&conn, &mut battle, &state)?;
        Ok(AutoBattleResponse {
            view: BattleView { battle, state },
            turns_played: turns_played as i32,
            stop_reason,
        })
    }
}

/// Loads a battle that can still accept turns.
fn load_active_battle_locked(
    conn: &Connection,
    battle_id: &str,
) -> Result<(Battle, BattleRuntimeState), BattleError> {
    let battle = get_battle_locked(conn, battle_id)
        .map_err(|_| BattleError::BattleNotFound)?
        .ok_or(BattleError::BattleNotFound)?;
    let state = parse_battle_state(battle.battle_log.as_deref().unwrap_or("{}"))
        .map_err(|_| BattleError::Persistence)?;

    if state.is_finished {
        return Err(BattleError::BattleFinished);
    }
    Ok((battle, state))
}

/// Saves the battle state, first recording the result and granting rewards
/// when the state has just finished.
fn persist_battle_progress_locked(
    conn: &Connection,
    battle: &mut Battle,
    state: &BattleRuntimeState,
) -> Result<(), BattleError> {
    if state.is_finished {
        battle.winner_pet_id = state.winner_pet_id.clone();
        battle.ended_at = Some(chrono::Utc::now().to_rfc3339());
        apply_battle_rewards_locked(conn, state).map_err(|_| BattleError::Persistence)?;
    }

    update_battle_locked(conn, battle, state).map_err(|_| BattleError::Persistence)
}

pub(super) fn validate_battle_pet_ready(pet: &Pet) -> Result<(), BattleError> {
    if pet.owner_id.is_none() || pet.is_stray {
        return Err(BattleError::StrayPet);
    }
    if pet.energy < 30 {
        return Err(BattleError::NotEnoughEnergy {
            pet_id: pet.id.clone(),
            required: 30,
            current: pet.energy,
        });
    }
    if pet.health < 50 {
        return Err(BattleError::NotHealthyEnough {
            pet_id: pet.id.clone(),
            required: 50,
            current: pet.health,
        });
    }
    if let Some(remaining_seconds) = remaining_cooldown_seconds(pet.last_battle_at.as_deref(), 5) {
        return Err(BattleError::BattleCooldown {
            pet_id: pet.id.clone(),
            remaining_seconds,
        });
    }
    Ok(())
}

fn build_battle_pet_state_locked(conn: &Connection, pet: &Pet) -> rusqlite::Result<BattlePetState> {
    let template_id = pet
        .species_template_id
        .as_deref()
        .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let template = get_species_template_locked(conn, template_id)?
        .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let equipped_skills = list_pet_skills_locked(conn, &pet.id)?
        .into_iter()
        .filter(|skill| skill.is_equipped)
        .collect::<Vec<_>>();
    let stats = pet.calculate_stats(&template.base_stats());

    Ok(BattlePetState {
        pet_id: pet.id.clone(),
        name: pet.name.clone(),
        species_name: template.name.clone(),
        species_template_id: template.id.clone(),
        element: template.element.clone(),
        level: pet.level,
        owner_id: pet.owner_id.clone(),
        current_hp: stats.hp,
        max_hp: stats.hp,
        status: None,
        stats,
        stages: StatStages::default(),
        equipped_skills,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BattleSide {
    Challenger,
    Defender,
}

fn resolve_battle_turn_state(
    state: &mut BattleRuntimeState,
    challenger_skill: &PetSkillDetail,
    defender_skill: &PetSkillDetail,
    rng: &mut impl Rng,
) {
    let order = battle_action_order(&state.challenger, &state.defender, rng);
    let mut turn_log = BattleTurnLog {
        turn: state.turn,
        order: order
            .iter()
            .map(|side| match side {
                BattleSide::Challenger => state.challenger.pet_id.clone(),
                BattleSide::Defender => state.defender.pet_id.clone(),
            })
            .collect(),
        events: Vec::new(),
        end_of_turn: Vec::new(),
    };

    for side in order {
        if state.is_finished {
            break;
        }

        let selected_skill = match side {
            BattleSide::Challenger => challenger_skill,
            BattleSide::Defender => defender_skill,
        };

        let event = execute_battle_action(state, side, selected_skill, rng);
        if event.target_pet_id == state.challenger.pet_id && state.challenger.current_hp == 0 {
            state.is_finished = true;
            state.winner_pet_id = Some(state.defender.pet_id.clone());
        }
        if event.target_pet_id == state.defender.pet_id && state.defender.current_hp == 0 {
            state.is_finished = true;
            state.winner_pet_id = Some(state.challenger.pet_id.clone());
        }
        turn_log.events.push(event);
    }

    if !state.is_finished {
        apply_end_of_turn_statuses(state, &mut turn_log);
    }

    state.turns.push(turn_log);
    if !state.is_finished {
        state.turn += 1;
    }
}

fn battle_action_order(
    challenger: &BattlePetState,
    defender: &BattlePetState,
    rng: &mut impl Rng,
) -> [BattleSide; 2] {
    let challenger_speed = effective_stat(challenger, BattleStat::Speed);
    let defender_speed = effective_stat(defender, BattleStat::Speed);

    if challenger_speed > defender_speed {
        [BattleSide::Challenger, BattleSide::Defender]
    } else if defender_speed > challenger_speed {
        [BattleSide::Defender, BattleSide::Challenger]
    } else if rng.random_bool(0.5) {
        [BattleSide::Challenger, BattleSide::Defender]
    } else {
        [BattleSide::Defender, BattleSide::Challenger]
    }
}

fn execute_battle_action(
    state: &mut BattleRuntimeState,
    acting_side: BattleSide,
    selected_skill: &PetSkillDetail,
    rng: &mut impl Rng,
) -> BattleTurnEvent {
    let (actor, target) = match acting_side {
        BattleSide::Challenger => (&mut state.challenger, &mut state.defender),
        BattleSide::Defender => (&mut state.defender, &mut state.challenger),
    };

    let mut notes = Vec::new();
    if actor.current_hp == 0 {
        notes.push("The acting pet had already fainted.".to_string());
        return BattleTurnEvent {
            actor_pet_id: actor.pet_id.clone(),
            target_pet_id: target.pet_id.clone(),
            skill_id: selected_skill.skill_id.clone(),
            skill_name: selected_skill.skill.name.clone(),
            hit: false,
            damage: 0,
            critical: false,
            effectiveness: 1.0,
            applied_status: None,
            notes,
        };
    }

    if let Some(reason) = handle_pre_action_status(actor, selected_skill, rng) {
        notes.push(reason);
        return BattleTurnEvent {
            actor_pet_id: actor.pet_id.clone(),
            target_pet_id: target.pet_id.clone(),
            skill_id: selected_skill.skill_id.clone(),
            skill_name: selected_skill.skill.name.clone(),
            hit: false,
            damage: 0,
            critical: false,
            effectiveness: 1.0,
            applied_status: None,
            notes,
        };
    }

    let hit = if selected_skill.skill.accuracy >= 100 {
        true
    } else {
        rng.random_range(1..=100) <= selected_skill.skill.accuracy
    };
    if !hit {
        notes.push("The attack missed.".to_string());
        return BattleTurnEvent {
            actor_pet_id: actor.pet_id.clone(),
            target_pet_id: target.pet_id.clone(),
            skill_id: selected_skill.skill_id.clone(),
            skill_name: selected_skill.skill.name.clone(),
            hit: false,
            damage: 0,
            critical: false,
            effectiveness: 1.0,
            applied_status: None,
            notes,
        };
    }

    let skill_category = selected_skill.skill.category_value();
    let skill_element = selected_skill.skill.element_type();
    let effectiveness = skill_effectiveness(skill_element.as_ref(), target);

    let critical = rng.random_range(0..10000) < 625;
    let random_factor = rng.random_range(85..=100) as f64 / 100.0;
    let mut damage = 0;

    if !matches!(skill_category, Some(SkillCategory::Status)) && effectiveness > 0.0 {
        let raw_damage = base_damage(actor, target, &selected_skill.skill);
        let stab = stab_multiplier(actor, skill_element.as_ref());
        let crit_multiplier = if critical { 1.5 } else { 1.0 };
        let calculated_damage =
            (raw_damage * effectiveness * stab * random_factor * crit_multiplier).floor() as i32;
        damage = calculated_damage.max(1);
        target.current_hp = (target.current_hp - damage).max(0);
    }

    if effectiveness == 0.0 {
        notes.push("It had no effect.".to_string());
    } else if effectiveness > 1.0 {
        notes.push("It was super effective.".to_string());
    } else if effectiveness < 1.0 {
        notes.push("The target resisted the attack.".to_string());
    }

    if skill_element
        .as_ref()
        .is_some_and(|element| matches!(element, ElementType::Fire))
        && matches!(target.status, Some(StatusCondition::Freeze))
    {
        target.status = None;
        notes.push("The target thawed out from the fire attack.".to_string());
    }

    let applied_status = apply_skill_effect(actor, target, &selected_skill.skill, rng, &mut notes);

    BattleTurnEvent {
        actor_pet_id: actor.pet_id.clone(),
        target_pet_id: target.pet_id.clone(),
        skill_id: selected_skill.skill_id.clone(),
        skill_name: selected_skill.skill.name.clone(),
        hit: true,
        damage,
        critical,
        effectiveness,
        applied_status,
        notes,
    }
}

/// Element multiplier of a skill against the target, `1.0` when either element is unknown.
pub(super) fn skill_effectiveness(
    skill_element: Option<&ElementType>,
    target: &BattlePetState,
) -> f64 {
    match (skill_element, ElementType::from_str(&target.element)) {
        (Some(attacker_type), Some(defender_type)) => {
            ElementType::effectiveness(attacker_type, &defender_type)
        }
        _ => 1.0,
    }
}

/// Same-element attack bonus.
pub(super) fn stab_multiplier(actor: &BattlePetState, skill_element: Option<&ElementType>) -> f64 {
    if skill_element.is_some_and(|element| element.as_str() == actor.element) {
        1.5
    } else {
        1.0
    }
}

/// Damage of a damaging skill before the element, STAB, critical, and random modifiers.
pub(super) fn base_damage(actor: &BattlePetState, target: &BattlePetState, skill: &Skill) -> f64 {
    let category = skill.category_value();
    let offensive_stat = match category {
        Some(SkillCategory::Physical) => BattleStat::Attack,
        Some(SkillCategory::Special) => BattleStat::SpecialAttack,
        _ => BattleStat::Attack,
    };
    let defensive_stat = match category {
        Some(SkillCategory::Physical) => BattleStat::Defense,
        Some(SkillCategory::Special) => BattleStat::SpecialDefense,
        _ => BattleStat::Defense,
    };

    let offense = effective_stat(actor, offensive_stat).max(1.0);
    let defense = effective_stat(target, defensive_stat).max(1.0);
    (((2.0 * actor.level as f64 / 5.0 + 2.0) * skill.power as f64 * (offense / defense)) / 50.0)
        + 2.0
}

fn handle_pre_action_status(
    actor: &mut BattlePetState,
    selected_skill: &PetSkillDetail,
    rng: &mut impl Rng,
) -> Option<String> {
    match actor.status {
        Some(StatusCondition::Freeze) => {
            if rng.random_range(1..=100) <= 20 {
                actor.status = None;
                None
            } else {
                Some(format!(
                    "{} is frozen solid and cannot use {}.",
                    actor.name, selected_skill.skill.name
                ))
            }
        }
        Some(StatusCondition::Paralysis) => {
            if rng.random_range(1..=100) <= 25 {
                Some(format!("{} is paralyzed and cannot move.", actor.name))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn apply_skill_effect(
    actor: &mut BattlePetState,
    target: &mut BattlePetState,
    skill: &Skill,
    rng: &mut impl Rng,
    notes: &mut Vec<String>,
) -> Option<StatusCondition> {
    let effect = skill.parsed_effect()?;
    if rng.random_range(1..=100) > effect.chance.max(1) {
        return None;
    }

    let affected_pet = match effect.target {
        EffectTarget::SelfTarget => actor,
        EffectTarget::Opponent => target,
    };

    match effect.effect {
        SkillEffectKind::InflictStatus { status } => {
            if affected_pet.status.is_none() {
                affected_pet.status = Some(status);
                notes.push(format!("{} is now {:?}.", affected_pet.name, status).to_lowercase());
                Some(status)
            } else {
                None
            }
        }
        SkillEffectKind::ModifyStage { stat, stages } => {
            let current_stage = match stat {
                BattleStat::Attack => &mut affected_pet.stages.attack,
                BattleStat::Defense => &mut affected_pet.stages.defense,
                BattleStat::SpecialAttack => &mut affected_pet.stages.spatk,
                BattleStat::SpecialDefense => &mut affected_pet.stages.spdef,
                BattleStat::Speed => &mut affected_pet.stages.speed,
            };
            *current_stage = (*current_stage + stages).clamp(-6, 6);
            notes.push(format!(
                "{}'s {:?} stage changed by {}.",
                affected_pet.name, stat, stages
            ));
            None
        }
        SkillEffectKind::ClearStatus => {
            affected_pet.status = None;
            notes.push(format!(
                "{} was cleansed of status effects.",
                affected_pet.name
            ));
            None
        }
    }
}

fn apply_end_of_turn_statuses(state: &mut BattleRuntimeState, turn_log: &mut BattleTurnLog) {
    let challenger_fainted = apply_end_of_turn_status_for_pet(&mut state.challenger, turn_log);
    let defender_fainted = apply_end_of_turn_status_for_pet(&mut state.defender, turn_log);

    if challenger_fainted && !defender_fainted {
        state.is_finished = true;
        state.winner_pet_id = Some(state.defender.pet_id.clone());
    } else if defender_fainted && !challenger_fainted {
        state.is_finished = true;
        state.winner_pet_id = Some(state.challenger.pet_id.clone());
    }
}

fn apply_end_of_turn_status_for_pet(
    pet: &mut BattlePetState,
    turn_log: &mut BattleTurnLog,
) -> bool {
    let Some(status) = pet.status else {
        return false;
    };

    let damage = match status {
        StatusCondition::Poison => ((pet.max_hp as f64) * 0.06).ceil() as i32,
        StatusCondition::Burn => ((pet.max_hp as f64) * 0.03).ceil() as i32,
        StatusCondition::Paralysis | StatusCondition::Freeze => 0,
    }
    .max(0);

    if damage > 0 {
        pet.current_hp = (pet.current_hp - damage).max(0);
        turn_log.end_of_turn.push(format!(
            "{} took {} damage from {:?}.",
            pet.name, damage, status
        ));
    }

    pet.current_hp == 0
}

pub(super) fn effective_stat(pet: &BattlePetState, stat: BattleStat) -> f64 {
    let (base, stage) = match stat {
        BattleStat::Attack => (pet.stats.attack, pet.stages.attack),
        BattleStat::Defense => (pet.stats.defense, pet.stages.defense),
        BattleStat::SpecialAttack => (pet.stats.spatk, pet.stages.spatk),
        BattleStat::SpecialDefense => (pet.stats.spdef, pet.stages.spdef),
        BattleStat::Speed => (pet.stats.speed, pet.stages.speed),
    };

    let mut multiplier = stage_multiplier(stage);
    if matches!(pet.status, Some(StatusCondition::Burn))
        && matches!(stat, BattleStat::Attack | BattleStat::SpecialAttack)
    {
        multiplier *= 0.7;
    }
    if matches!(pet.status, Some(StatusCondition::Paralysis)) && stat == BattleStat::Speed {
        multiplier *= 0.5;
    }

    (base as f64 * multiplier).max(1.0)
}

fn stage_multiplier(stage: i32) -> f64 {
    if stage >= 0 {
        (2 + stage) as f64 / 2.0
    } else {
        2.0 / (2 - stage) as f64
    }
}

fn apply_battle_rewards_locked(
    conn: &Connection,
    state: &BattleRuntimeState,
) -> rusqlite::Result<()> {
    let Some(winner_pet_id) = state.winner_pet_id.as_deref() else {
        return Ok(());
    };
    let loser_pet_id = if winner_pet_id == state.challenger.pet_id {
        state.defender.pet_id.as_str()
    } else {
        state.challenger.pet_id.as_str()
    };

    let now = chrono::Utc::now();
    let mut winner_pet = get_pet_by_id_locked(conn, winner_pet_id)?
        .ok_or(rusqlite::Error::QueryReturnedNoRows)?
        .with_decay()
        .with_daily_reset(now);
    let mut loser_pet = get_pet_by_id_locked(conn, loser_pet_id)?
        .ok_or(rusqlite::Error::QueryReturnedNoRows)?
        .with_decay()
        .with_daily_reset(now);

    let winner_xp = 50 + loser_pet.level * 2;
    let loser_xp = 10 + winner_pet.level;
    apply_experience_gain_capped(&mut winner_pet, winner_xp);
    apply_experience_gain_capped(&mut loser_pet, loser_xp);
    award_ev_from_opponent(
        &mut winner_pet,
        conn,
        loser_pet.species_template_id.as_deref(),
    )?;

    let timestamp = now.to_rfc3339();
    winner_pet.last_battle_at = Some(timestamp.clone());
    loser_pet.last_battle_at = Some(timestamp);
    sync_pet_skills_locked(conn, &winner_pet)?;
    sync_pet_skills_locked(conn, &loser_pet)?;
    update_pet_locked(conn, &winner_pet)?;
    update_pet_locked(conn, &loser_pet)?;

    if let Some(owner_id) = winner_pet.owner_id.as_deref() {
        add_pet_coins_locked(conn, owner_id, 5)?;
    }
    if let Some(owner_id) = loser_pet.owner_id.as_deref() {
        add_pet_coins_locked(conn, owner_id, 1)?;
    }

    Ok(())
}

fn award_ev_from_opponent(
    pet: &mut Pet,
    conn: &Connection,
    species_template_id: Option<&str>,
) -> rusqlite::Result<()> {
    let Some(template_id) = species_template_id else {
        return Ok(());
    };
    let Some(template) = get_species_template_locked(conn, template_id)? else {
        return Ok(());
    };

    let total_ev =
        pet.ev_hp + pet.ev_attack + pet.ev_defense + pet.ev_spatk + pet.ev_spdef + pet.ev_speed;
    if total_ev >= 510 {
        return Ok(());
    }

    let best_stat = [
        ("hp", template.base_hp),
        ("attack", template.base_attack),
        ("defense", template.base_defense),
        ("spatk", template.base_spatk),
        ("spdef", template.base_spdef),
        ("speed", template.base_speed),
    ]
    .into_iter()
    .max_by_key(|(_, value)| *value)
    .map(|(stat, _)| stat)
    .unwrap_or("attack");

    match best_stat {
        "hp" if pet.ev_hp < 252 => pet.ev_hp += 1,
        "attack" if pet.ev_attack < 252 => pet.ev_attack += 1,
        "defense" if pet.ev_defense < 252 => pet.ev_defense += 1,
        "spatk" if pet.ev_spatk < 252 => pet.ev_spatk += 1,
        "spdef" if pet.ev_spdef < 252 => pet.ev_spdef += 1,
        "speed" if pet.ev_speed < 252 => pet.ev_speed += 1,
        _ => {}
    }
    Ok(())
}
