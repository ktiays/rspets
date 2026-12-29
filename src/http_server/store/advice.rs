//! Server-side care planning for `GET /pets/{id}/next-actions`.
//!
//! The planner reuses the interaction rules that the action endpoints enforce, so
//! `available` always agrees with what the matching endpoint would accept.

use super::{
    DbStore,
    battle::validate_battle_pet_ready,
    queries::{
        PetInteraction, ensure_interaction_allowed, get_pet_by_id_locked,
        interaction_cooldown_remaining, list_pet_skills_locked, remaining_cooldown_seconds,
    },
};
use crate::http_server::models::{
    ActionBlocker, BattleError, BattleReadiness, NextActionsResponse, Pet, PetActionAdvice,
};
use rusqlite::Connection;

const DAILY_EXPERIENCE_CAP: i32 = 300;
/// Growth actions are only suggested while the pet keeps at least this much energy.
const GROWTH_MIN_ENERGY: i32 = 60;

/// The result of evaluating every interaction against a pet's current state.
pub(super) struct ActionPlan {
    /// Recommended actions first in priority order, then the rest in a fixed order.
    pub(super) actions: Vec<PetActionAdvice>,
    /// Set when nothing is recommended but a needed action is only waiting on a cooldown.
    pub(super) next_available_in_seconds: Option<i64>,
}

struct Need {
    urgency: i32,
    reason: String,
}

impl DbStore {
    pub async fn next_actions(&self, pet_id: &str) -> Option<NextActionsResponse> {
        let conn = self.conn.lock().await;
        let pet = get_pet_by_id_locked(&conn, pet_id)
            .ok()??
            .with_decay()
            .with_daily_reset(chrono::Utc::now());

        let plan = plan_actions(&pet);
        let suggested_action = plan
            .actions
            .first()
            .filter(|advice| advice.recommended)
            .map(|advice| advice.action.clone());
        let next_available_in_seconds = if suggested_action.is_some() {
            None
        } else {
            plan.next_available_in_seconds
        };

        Some(NextActionsResponse {
            pet_id: pet.id.clone(),
            mood: pet.mood().to_string(),
            suggested_action,
            next_available_in_seconds,
            daily_experience_remaining: (DAILY_EXPERIENCE_CAP - pet.daily_exp_gained).max(0),
            actions: plan.actions,
            battle: battle_readiness_locked(&conn, &pet),
        })
    }
}

/// What the pet's state calls for from `interaction`, ignoring whether it is allowed right now.
fn need_for(pet: &Pet, interaction: PetInteraction, has_care_need: bool) -> Option<Need> {
    let need = |urgency: i32, reason: String| Some(Need { urgency, reason });
    match interaction {
        PetInteraction::Heal if pet.health < 40 => {
            need(100, format!("Health is {} (below 40).", pet.health))
        }
        PetInteraction::Heal if pet.health < 70 => {
            need(60, format!("Health is {} (below 70).", pet.health))
        }
        PetInteraction::Feed if pet.hunger < 20 => {
            need(90, format!("Hunger is {} (below 20).", pet.hunger))
        }
        PetInteraction::Feed if pet.hunger < 40 => {
            need(70, format!("Hunger is {} (below 40).", pet.hunger))
        }
        PetInteraction::Sleep if pet.energy < 20 => {
            need(85, format!("Energy is {} (below 20).", pet.energy))
        }
        PetInteraction::Sleep if pet.energy < 40 => {
            need(50, format!("Energy is {} (below 40).", pet.energy))
        }
        PetInteraction::Play if pet.happiness < 30 => {
            need(65, format!("Happiness is {} (below 30).", pet.happiness))
        }
        PetInteraction::Play if pet.happiness < 50 => {
            need(35, format!("Happiness is {} (below 50).", pet.happiness))
        }
        PetInteraction::Groom if pet.cleanliness < 40 => need(
            40,
            format!("Cleanliness is {} (below 40).", pet.cleanliness),
        ),
        PetInteraction::Train if !has_care_need && pet.energy >= GROWTH_MIN_ENERGY => need(
            20,
            "Care needs are met and the pet has spare energy to train.".to_string(),
        ),
        PetInteraction::Explore if !has_care_need && pet.energy >= GROWTH_MIN_ENERGY => need(
            15,
            "Care needs are met and the pet has spare energy to explore.".to_string(),
        ),
        _ => None,
    }
}

pub(super) fn plan_actions(pet: &Pet) -> ActionPlan {
    let is_care = |interaction: &PetInteraction| {
        !matches!(interaction, PetInteraction::Train | PetInteraction::Explore)
    };
    let has_care_need = PetInteraction::ALL
        .iter()
        .filter(|interaction| is_care(interaction))
        .any(|interaction| need_for(pet, *interaction, false).is_some());

    struct Evaluated {
        advice: PetActionAdvice,
        urgency: Option<i32>,
        waiting_on_cooldown: bool,
    }

    let mut evaluated = PetInteraction::ALL
        .iter()
        .map(|&interaction| {
            let blocker = ensure_interaction_allowed(pet, interaction).err();
            let available = blocker.is_none();
            let cooldown_remaining_seconds = interaction_cooldown_remaining(pet, interaction);
            let need = need_for(pet, interaction, has_care_need);
            let recommended = available && need.is_some();

            Evaluated {
                waiting_on_cooldown: need.is_some() && !available && cooldown_remaining_seconds > 0,
                urgency: recommended.then(|| need.as_ref().map_or(0, |need| need.urgency)),
                advice: PetActionAdvice {
                    action: interaction.name().to_string(),
                    available,
                    recommended,
                    priority: None,
                    reason: need.map(|need| need.reason),
                    cooldown_remaining_seconds,
                    blocked_by: blocker.map(|error| ActionBlocker {
                        code: error.code(),
                        message: error.message(),
                    }),
                },
            }
        })
        .collect::<Vec<_>>();

    let next_available_in_seconds = evaluated
        .iter()
        .filter(|item| item.waiting_on_cooldown)
        .map(|item| item.advice.cooldown_remaining_seconds)
        .min();

    // Stable sort: recommended actions by descending urgency, everything else keeps its order.
    evaluated.sort_by_key(|item| std::cmp::Reverse(item.urgency));
    let mut actions = Vec::with_capacity(evaluated.len());
    let mut priority = 0;
    for mut item in evaluated {
        if item.advice.recommended {
            priority += 1;
            item.advice.priority = Some(priority);
        }
        actions.push(item.advice);
    }

    ActionPlan {
        actions,
        next_available_in_seconds,
    }
}

fn battle_readiness_locked(conn: &Connection, pet: &Pet) -> BattleReadiness {
    let cooldown_remaining_seconds =
        remaining_cooldown_seconds(pet.last_battle_at.as_deref(), 5).unwrap_or(0);
    let has_equipped_skill = list_pet_skills_locked(conn, &pet.id)
        .map(|skills| skills.iter().any(|skill| skill.is_equipped))
        .unwrap_or(false);

    let blocker = validate_battle_pet_ready(pet).err().or_else(|| {
        (!has_equipped_skill).then(|| BattleError::NoEquippedSkills {
            pet_id: pet.id.clone(),
        })
    });

    BattleReadiness {
        ready: blocker.is_none(),
        cooldown_remaining_seconds,
        blocked_by: blocker.map(|error| ActionBlocker {
            code: error.code().to_string(),
            message: error.message(),
        }),
    }
}
