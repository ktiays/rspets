use chrono::{DateTime, Datelike, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

// ============================================================================
// Element Types
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, ToSchema)]
pub enum ElementType {
    Normal,
    Fire,
    Water,
    Grass,
    Electric,
    Ice,
    Ground,
    Flying,
}

impl ElementType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ElementType::Normal => "normal",
            ElementType::Fire => "fire",
            ElementType::Water => "water",
            ElementType::Grass => "grass",
            ElementType::Electric => "electric",
            ElementType::Ice => "ice",
            ElementType::Ground => "ground",
            ElementType::Flying => "flying",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "normal" => Some(Self::Normal),
            "fire" => Some(Self::Fire),
            "water" => Some(Self::Water),
            "grass" => Some(Self::Grass),
            "electric" => Some(Self::Electric),
            "ice" => Some(Self::Ice),
            "ground" => Some(Self::Ground),
            "flying" => Some(Self::Flying),
            _ => None,
        }
    }

    /// Returns the effectiveness multiplier from the compact eight-element chart.
    pub fn effectiveness(attacker: &ElementType, defender: &ElementType) -> f64 {
        use ElementType::*;

        match (attacker, defender) {
            (Fire, Water) => 0.5,
            (Fire, Grass) | (Fire, Ice) => 2.0,
            (Water, Fire) | (Water, Ground) => 2.0,
            (Water, Grass) => 0.5,
            (Grass, Fire) => 0.5,
            (Grass, Water) | (Grass, Ground) => 2.0,
            (Grass, Flying) => 0.5,
            (Electric, Water) | (Electric, Flying) => 2.0,
            (Electric, Ground) => 0.0,
            (Ice, Grass) | (Ice, Ground) | (Ice, Flying) => 2.0,
            (Ground, Fire) | (Ground, Electric) => 2.0,
            (Ground, Grass) => 0.5,
            (Ground, Flying) => 0.0,
            (Flying, Grass) | (Flying, Ground) => 2.0,
            (Flying, Electric) => 0.5,
            _ => 1.0,
        }
    }
}

// ============================================================================
// Rarity
// ============================================================================

#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, ToSchema,
)]
pub enum Rarity {
    Common,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Rare => "rare",
            Rarity::Epic => "epic",
            Rarity::Legendary => "legendary",
        }
    }
}

// ============================================================================
// Battle Data
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq, ToSchema)]
pub struct BattleStats {
    pub hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub spatk: i32,
    pub spdef: i32,
    pub speed: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct SkillLearnEntry {
    pub skill_id: String,
    pub learn_level: i32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, ToSchema)]
pub enum StatusCondition {
    Poison,
    Burn,
    Paralysis,
    Freeze,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, ToSchema)]
pub enum BattleStat {
    Attack,
    Defense,
    SpecialAttack,
    SpecialDefense,
    Speed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, ToSchema)]
pub enum EffectTarget {
    SelfTarget,
    Opponent,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillEffectKind {
    InflictStatus { status: StatusCondition },
    ModifyStage { stat: BattleStat, stages: i32 },
    ClearStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct SkillEffect {
    pub target: EffectTarget,
    pub chance: i32,
    pub effect: SkillEffectKind,
}

// ============================================================================
// Pet Model
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Pet {
    pub id: String,
    pub name: String,
    pub species: String,
    pub owner_id: Option<String>,
    pub adopted_at: String,
    pub hunger: i32,
    pub happiness: i32,
    pub energy: i32,
    pub health: i32,
    #[serde(default = "default_stat_max")]
    pub cleanliness: i32,
    #[serde(default = "default_level")]
    pub level: i32,
    #[serde(default = "default_zero")]
    pub experience: i32,
    #[serde(default)]
    pub last_interacted_at: Option<String>,
    #[serde(default = "default_false")]
    pub is_stray: bool,

    #[serde(default)]
    pub species_template_id: Option<String>,
    #[serde(default)]
    pub element: Option<String>,
    #[serde(default)]
    pub rarity: Option<String>,

    #[serde(default = "default_zero")]
    pub iv_hp: i32,
    #[serde(default = "default_zero")]
    pub iv_attack: i32,
    #[serde(default = "default_zero")]
    pub iv_defense: i32,
    #[serde(default = "default_zero")]
    pub iv_spatk: i32,
    #[serde(default = "default_zero")]
    pub iv_spdef: i32,
    #[serde(default = "default_zero")]
    pub iv_speed: i32,

    #[serde(default = "default_zero")]
    pub ev_hp: i32,
    #[serde(default = "default_zero")]
    pub ev_attack: i32,
    #[serde(default = "default_zero")]
    pub ev_defense: i32,
    #[serde(default = "default_zero")]
    pub ev_spatk: i32,
    #[serde(default = "default_zero")]
    pub ev_spdef: i32,
    #[serde(default = "default_zero")]
    pub ev_speed: i32,

    #[serde(default = "default_zero")]
    pub daily_exp_gained: i32,
    #[serde(default)]
    pub last_daily_reset: Option<String>,
    #[serde(default)]
    pub last_train_at: Option<String>,
    #[serde(default)]
    pub last_explore_at: Option<String>,
    #[serde(default)]
    pub last_play_at: Option<String>,
    #[serde(default)]
    pub last_groom_at: Option<String>,
    #[serde(default)]
    pub last_battle_at: Option<String>,
    #[serde(default)]
    pub last_gacha_at: Option<String>,
}

fn default_stat_max() -> i32 {
    100
}

fn default_level() -> i32 {
    1
}

fn default_zero() -> i32 {
    0
}

fn default_false() -> bool {
    false
}

impl Pet {
    pub fn last_interaction_time(&self) -> &str {
        self.last_interacted_at
            .as_deref()
            .unwrap_or(&self.adopted_at)
    }

    pub fn max_energy(&self) -> i32 {
        100 + self.level * 2
    }

    /// Applies offline decay and natural energy recovery based on elapsed whole hours.
    pub fn with_decay(&self) -> Self {
        let mut pet = self.clone();
        let now = Utc::now();
        let last = match DateTime::parse_from_rfc3339(self.last_interaction_time()) {
            Ok(parsed) => parsed.with_timezone(&Utc),
            Err(_) => now,
        };
        let hours = (now - last).num_hours().max(0) as i32;

        if hours > 0 {
            pet.hunger = (pet.hunger - hours * 3).max(0);
            pet.happiness = (pet.happiness - hours * 2).max(0);
            pet.cleanliness = (pet.cleanliness - hours * 2).max(0);

            let neglect = (pet.hunger < 30) as i32
                + (pet.happiness < 20) as i32
                + (pet.cleanliness < 20) as i32;
            if neglect > 0 {
                pet.health = (pet.health - hours * neglect * 2).max(0);
            }

            pet.energy = (pet.energy + hours * 10).min(pet.max_energy());
        }

        pet
    }

    pub fn with_daily_reset(&self, now: DateTime<Utc>) -> Self {
        let mut pet = self.clone();
        let today_start = Utc
            .with_ymd_and_hms(now.year(), now.month(), now.day(), 0, 0, 0)
            .single()
            .expect("valid UTC date");

        let needs_reset = self
            .last_daily_reset
            .as_deref()
            .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
            .map(|value| value.with_timezone(&Utc) < today_start)
            .unwrap_or(true);

        if needs_reset {
            pet.daily_exp_gained = 0;
            pet.last_daily_reset = Some(today_start.to_rfc3339());
        }

        pet
    }

    pub fn mood(&self) -> &'static str {
        if self.health < 20 {
            "critical"
        } else if self.health < 40 {
            "sick"
        } else if self.hunger < 20 {
            "starving"
        } else if self.hunger < 40 {
            "hungry"
        } else if self.energy < 20 {
            "exhausted"
        } else if self.happiness < 20 {
            "depressed"
        } else if self.happiness < 40 {
            "sad"
        } else if self.cleanliness < 30 {
            "filthy"
        } else if self.hunger > 80 && self.happiness > 80 && self.energy > 80 && self.health > 80 {
            "ecstatic"
        } else if self.happiness > 70 && self.energy > 50 {
            "happy"
        } else if self.energy < 40 {
            "sleepy"
        } else {
            "content"
        }
    }

    pub fn add_experience(&mut self, amount: i32) {
        self.experience += amount;
        loop {
            let threshold = self.level * 100;
            if self.experience < threshold {
                break;
            }
            self.experience -= threshold;
            self.level += 1;
        }
    }

    pub fn touch(&mut self) {
        self.last_interacted_at = Some(Utc::now().to_rfc3339());
    }

    pub fn calculate_stats(&self, base: &BattleStats) -> BattleStats {
        let level = self.level as f64;

        let calc_hp = |base_value: i32, iv: i32, ev: i32| -> i32 {
            (((2 * base_value + iv + ev / 4) as f64 * level / 100.0) + level + 10.0) as i32
        };

        let calc_other = |base_value: i32, iv: i32, ev: i32| -> i32 {
            (((2 * base_value + iv + ev / 4) as f64 * level / 100.0) + 5.0) as i32
        };

        BattleStats {
            hp: calc_hp(base.hp, self.iv_hp, self.ev_hp),
            attack: calc_other(base.attack, self.iv_attack, self.ev_attack),
            defense: calc_other(base.defense, self.iv_defense, self.ev_defense),
            spatk: calc_other(base.spatk, self.iv_spatk, self.ev_spatk),
            spdef: calc_other(base.spdef, self.iv_spdef, self.ev_spdef),
            speed: calc_other(base.speed, self.iv_speed, self.ev_speed),
        }
    }
}

// ============================================================================
// User Model
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct User {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

// ============================================================================
// Catalog Data
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SpeciesTemplate {
    pub id: String,
    pub name: String,
    pub element: String,
    pub rarity: String,
    pub base_hp: i32,
    pub base_attack: i32,
    pub base_defense: i32,
    pub base_spatk: i32,
    pub base_spdef: i32,
    pub base_speed: i32,
    pub skill_pool: String,
    pub description: String,
}

impl SpeciesTemplate {
    pub fn base_stats(&self) -> BattleStats {
        BattleStats {
            hp: self.base_hp,
            attack: self.base_attack,
            defense: self.base_defense,
            spatk: self.base_spatk,
            spdef: self.base_spdef,
            speed: self.base_speed,
        }
    }

    pub fn skill_learn_entries(&self) -> Vec<SkillLearnEntry> {
        serde_json::from_str(&self.skill_pool).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub enum SkillCategory {
    Physical,
    Special,
    Status,
}

impl SkillCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            SkillCategory::Physical => "physical",
            SkillCategory::Special => "special",
            SkillCategory::Status => "status",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "physical" => Some(Self::Physical),
            "special" => Some(Self::Special),
            "status" => Some(Self::Status),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub category: String,
    pub element: String,
    pub power: i32,
    pub accuracy: i32,
    pub effect: Option<String>,
    pub description: String,
}

impl Skill {
    pub fn category_value(&self) -> Option<SkillCategory> {
        SkillCategory::from_str(&self.category)
    }

    pub fn element_type(&self) -> Option<ElementType> {
        ElementType::from_str(&self.element)
    }

    pub fn parsed_effect(&self) -> Option<SkillEffect> {
        self.effect
            .as_deref()
            .and_then(|value| serde_json::from_str(value).ok())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PetSkillDetail {
    pub pet_id: String,
    pub skill_id: String,
    pub learned_at_level: i32,
    pub is_equipped: bool,
    pub skill: Skill,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UserResource {
    pub user_id: String,
    #[serde(default = "default_zero")]
    pub pet_coins: i32,
    #[serde(default = "default_zero")]
    pub gacha_pity_counter: i32,
    pub last_daily_bonus: Option<String>,
    #[serde(default = "default_false")]
    pub starter_gacha_claimed: bool,
    pub last_gacha_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Battle {
    pub id: String,
    pub challenger_pet_id: String,
    pub defender_pet_id: String,
    pub winner_pet_id: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub battle_log: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, ToSchema)]
pub struct StatStages {
    pub attack: i32,
    pub defense: i32,
    pub spatk: i32,
    pub spdef: i32,
    pub speed: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BattlePetState {
    pub pet_id: String,
    pub name: String,
    pub species_name: String,
    pub species_template_id: String,
    pub element: String,
    pub level: i32,
    pub owner_id: Option<String>,
    pub current_hp: i32,
    pub max_hp: i32,
    pub status: Option<StatusCondition>,
    pub stats: BattleStats,
    pub stages: StatStages,
    pub equipped_skills: Vec<PetSkillDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BattleTurnEvent {
    pub actor_pet_id: String,
    pub target_pet_id: String,
    pub skill_id: String,
    pub skill_name: String,
    pub hit: bool,
    pub damage: i32,
    pub critical: bool,
    pub effectiveness: f64,
    pub applied_status: Option<StatusCondition>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BattleTurnLog {
    pub turn: i32,
    pub order: Vec<String>,
    pub events: Vec<BattleTurnEvent>,
    pub end_of_turn: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BattleRuntimeState {
    pub turn: i32,
    pub challenger: BattlePetState,
    pub defender: BattlePetState,
    pub turns: Vec<BattleTurnLog>,
    pub is_finished: bool,
    pub winner_pet_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BattleView {
    pub battle: Battle,
    pub state: BattleRuntimeState,
}

// ============================================================================
// Requests / Responses
// ============================================================================

#[derive(Debug, Deserialize, ToSchema)]
pub struct GachaRequest {
    pub user_id: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GachaResponse {
    pub pet: Option<Pet>,
    pub species_template_id: String,
    pub species_name: String,
    pub rarity: String,
    pub is_new_species: bool,
    pub remaining_coins: i32,
    pub refunded_coins: i32,
    pub message: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateUserRequest {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUserRequest {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RenamePetRequest {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EquipSkillsRequest {
    pub skill_ids: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdoptPetRequest {
    pub user_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TransferPetRequest {
    pub target_user_id: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PetInteractionResponse {
    pub pet: Pet,
    pub message: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PetSkillsResponse {
    pub pet_id: String,
    pub skills: Vec<PetSkillDetail>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PetStatusResponse {
    pub pet: Pet,
    pub mood: String,
    pub hours_since_last_interaction: i64,
    pub next_level_experience: i32,
    pub species_trait: String,
    pub battle_stats: Option<BattleStats>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorResponse {
    pub error: String,
    pub code: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBattleRequest {
    pub challenger_pet_id: String,
    pub defender_pet_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveBattleTurnRequest {
    pub challenger_skill_id: String,
    pub defender_skill_id: String,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BattleHistoryQuery {
    /// Maximum number of battles to return (default 20, capped at 100).
    pub limit: Option<u32>,
    /// Number of battles to skip, newest first (default 0).
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BattleLeaderboardQuery {
    /// Maximum number of entries to return (default 20, capped at 100).
    pub limit: Option<u32>,
    /// Minimum number of finished battles a pet needs to be ranked (default 3).
    pub min_battles: Option<u32>,
}

/// Why an action is currently unavailable, using the same codes and messages
/// as the error returned by the matching endpoint.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ActionBlocker {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PetActionAdvice {
    /// Interaction name: feed, play, sleep, groom, train, heal, or explore.
    pub action: String,
    /// Whether the endpoint would accept the request right now.
    pub available: bool,
    /// True when the action is available and the pet's state calls for it.
    pub recommended: bool,
    /// Rank among recommended actions; 1 should be done first.
    pub priority: Option<i32>,
    /// Why the pet's state calls for this action, when it does.
    pub reason: Option<String>,
    /// Seconds until time-based restrictions (global and per-action cooldowns) lift.
    pub cooldown_remaining_seconds: i64,
    pub blocked_by: Option<ActionBlocker>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BattleReadiness {
    pub ready: bool,
    pub cooldown_remaining_seconds: i64,
    pub blocked_by: Option<ActionBlocker>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct NextActionsResponse {
    pub pet_id: String,
    pub mood: String,
    /// The highest-priority recommended action, if any.
    pub suggested_action: Option<String>,
    /// When nothing is recommended yet, seconds until the soonest needed action unlocks.
    pub next_available_in_seconds: Option<i64>,
    pub daily_experience_remaining: i32,
    pub actions: Vec<PetActionAdvice>,
    pub battle: BattleReadiness,
}

/// Win/loss record over a pet's battles. `win_rate` is `wins / finished_battles`
/// and is `0.0` while no battle has finished.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BattleRecord {
    pub total_battles: i64,
    pub finished_battles: i64,
    pub wins: i64,
    pub losses: i64,
    pub in_progress: i64,
    pub win_rate: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BattleSummary {
    pub battle_id: String,
    pub challenger_pet_id: String,
    pub defender_pet_id: String,
    pub opponent_pet_id: String,
    pub opponent_name: Option<String>,
    pub winner_pet_id: Option<String>,
    /// One of `win`, `loss`, or `in_progress`, from the requested pet's perspective.
    pub result: String,
    pub turns: i32,
    pub started_at: String,
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PetBattleHistoryResponse {
    pub pet_id: String,
    pub record: BattleRecord,
    pub limit: u32,
    pub offset: u32,
    /// Battles ordered from newest to oldest.
    pub battles: Vec<BattleSummary>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BattleLeaderboardEntry {
    pub rank: i32,
    pub pet_id: String,
    pub pet_name: String,
    pub owner_id: Option<String>,
    pub level: i32,
    pub wins: i64,
    pub losses: i64,
    pub finished_battles: i64,
    pub win_rate: f64,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct AutoBattleRequest {
    /// Maximum number of turns to play in this call (default 100, capped at 200).
    pub max_turns: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutoBattleStopReason {
    /// The battle reached a winner.
    Finished,
    /// `max_turns` turns were played and the battle is still in progress.
    TurnLimit,
    /// Both pets fainted from end-of-turn status damage, so no winner can be decided.
    Stalemate,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AutoBattleResponse {
    #[serde(flatten)]
    pub view: BattleView,
    /// Turns played by this call, not the total turns of the battle.
    pub turns_played: i32,
    pub stop_reason: AutoBattleStopReason,
}

// ============================================================================
// Service Errors
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GachaError {
    UserNotFound,
    PetLimitReached { limit: i64 },
    CooldownActive { remaining_seconds: i64 },
    NotEnoughCoins { required: i32, current: i32 },
    NoTemplatesForRarity(Rarity),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PetActionError {
    NotFound,
    StrayPet,
    AlreadyHealthy,
    NotEnoughEnergy {
        required: i32,
        current: i32,
    },
    GlobalCooldown {
        remaining_seconds: i64,
    },
    ActionCooldown {
        action: &'static str,
        remaining_seconds: i64,
    },
    DailyExperienceLimitReached,
}

impl PetActionError {
    pub fn code(&self) -> String {
        match self {
            PetActionError::NotFound => "pet_not_found".to_string(),
            PetActionError::StrayPet => "stray_pet".to_string(),
            PetActionError::AlreadyHealthy => "already_healthy".to_string(),
            PetActionError::NotEnoughEnergy { .. } => "not_enough_energy".to_string(),
            PetActionError::GlobalCooldown { .. } => "global_interaction_cooldown".to_string(),
            PetActionError::ActionCooldown { action, .. } => format!("{action}_cooldown"),
            PetActionError::DailyExperienceLimitReached => {
                "daily_experience_limit_reached".to_string()
            }
        }
    }

    pub fn message(&self) -> String {
        match self {
            PetActionError::NotFound => "Pet was not found.".to_string(),
            PetActionError::StrayPet => "This action requires an owned pet.".to_string(),
            PetActionError::AlreadyHealthy => {
                "This pet does not need healing right now.".to_string()
            }
            PetActionError::NotEnoughEnergy { required, current } => {
                format!("Not enough energy. Required: {required}, current energy: {current}.")
            }
            PetActionError::GlobalCooldown { remaining_seconds } => format!(
                "This pet must wait {remaining_seconds} more seconds before any new interaction."
            ),
            PetActionError::ActionCooldown {
                action,
                remaining_seconds,
            } => format!(
                "The '{action}' action is still on cooldown for {remaining_seconds} more seconds."
            ),
            PetActionError::DailyExperienceLimitReached => {
                "This pet has already reached its daily experience cap.".to_string()
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PetSkillError {
    PetNotFound,
    InvalidLoadout,
    SkillNotLearned { skill_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattleError {
    BattleNotFound,
    PetNotFound,
    SamePet,
    StrayPet,
    LevelDifferenceTooHigh {
        difference: i32,
        limit: i32,
    },
    NotEnoughEnergy {
        pet_id: String,
        required: i32,
        current: i32,
    },
    NotHealthyEnough {
        pet_id: String,
        required: i32,
        current: i32,
    },
    BattleCooldown {
        pet_id: String,
        remaining_seconds: i64,
    },
    NoEquippedSkills {
        pet_id: String,
    },
    BattleFinished,
    InvalidSkillSelection {
        pet_id: String,
        skill_id: String,
    },
    Persistence,
}

impl BattleError {
    pub fn code(&self) -> &'static str {
        match self {
            BattleError::BattleNotFound => "battle_not_found",
            BattleError::PetNotFound => "pet_not_found",
            BattleError::SamePet => "same_pet",
            BattleError::StrayPet => "stray_pet",
            BattleError::LevelDifferenceTooHigh { .. } => "level_difference_too_high",
            BattleError::NotEnoughEnergy { .. } => "battle_not_enough_energy",
            BattleError::NotHealthyEnough { .. } => "battle_not_healthy_enough",
            BattleError::BattleCooldown { .. } => "battle_cooldown",
            BattleError::NoEquippedSkills { .. } => "no_equipped_skills",
            BattleError::BattleFinished => "battle_finished",
            BattleError::InvalidSkillSelection { .. } => "invalid_skill_selection",
            BattleError::Persistence => "battle_persistence_error",
        }
    }

    pub fn message(&self) -> String {
        match self {
            BattleError::BattleNotFound => "Battle was not found.".to_string(),
            BattleError::PetNotFound => "Pet was not found.".to_string(),
            BattleError::SamePet => "A battle requires two distinct pets.".to_string(),
            BattleError::StrayPet => "Only owned pets can enter battle.".to_string(),
            BattleError::LevelDifferenceTooHigh { difference, limit } => format!(
                "Battle creation rejected because the level difference is {difference}, above the allowed limit of {limit}."
            ),
            BattleError::NotEnoughEnergy {
                pet_id,
                required,
                current,
            } => format!(
                "Pet '{pet_id}' needs at least {required} energy to battle, but only has {current}."
            ),
            BattleError::NotHealthyEnough {
                pet_id,
                required,
                current,
            } => format!(
                "Pet '{pet_id}' needs at least {required} health to battle, but only has {current}."
            ),
            BattleError::BattleCooldown {
                pet_id,
                remaining_seconds,
            } => format!(
                "Pet '{pet_id}' must wait {remaining_seconds} more seconds before battling again."
            ),
            BattleError::NoEquippedSkills { pet_id } => {
                format!("Pet '{pet_id}' has no equipped skills available for battle.")
            }
            BattleError::BattleFinished => "This battle has already finished.".to_string(),
            BattleError::InvalidSkillSelection { pet_id, skill_id } => {
                format!("Skill '{skill_id}' is not currently equipped by pet '{pet_id}'.")
            }
            BattleError::Persistence => {
                "A persistence error occurred while handling the battle.".to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BattleStats, ElementType, Pet};

    fn sample_pet() -> Pet {
        Pet {
            id: "pet-1".to_string(),
            name: "Test Pet".to_string(),
            species: "legacy".to_string(),
            owner_id: Some("user-1".to_string()),
            adopted_at: "2026-04-23T00:00:00Z".to_string(),
            hunger: 80,
            happiness: 80,
            energy: 80,
            health: 100,
            cleanliness: 100,
            level: 50,
            experience: 0,
            last_interacted_at: Some("2026-04-23T00:00:00Z".to_string()),
            is_stray: false,
            species_template_id: Some("fire_001".to_string()),
            element: Some("fire".to_string()),
            rarity: Some("common".to_string()),
            iv_hp: 31,
            iv_attack: 20,
            iv_defense: 10,
            iv_spatk: 25,
            iv_spdef: 12,
            iv_speed: 18,
            ev_hp: 252,
            ev_attack: 128,
            ev_defense: 0,
            ev_spatk: 64,
            ev_spdef: 32,
            ev_speed: 16,
            daily_exp_gained: 0,
            last_daily_reset: None,
            last_train_at: None,
            last_explore_at: None,
            last_play_at: None,
            last_groom_at: None,
            last_battle_at: None,
            last_gacha_at: None,
        }
    }

    #[test]
    fn effectiveness_matches_the_compact_type_chart() {
        assert_eq!(
            ElementType::effectiveness(&ElementType::Fire, &ElementType::Grass),
            2.0
        );
        assert_eq!(
            ElementType::effectiveness(&ElementType::Electric, &ElementType::Ground),
            0.0
        );
        assert_eq!(
            ElementType::effectiveness(&ElementType::Ground, &ElementType::Flying),
            0.0
        );
        assert_eq!(
            ElementType::effectiveness(&ElementType::Flying, &ElementType::Electric),
            0.5
        );
        assert_eq!(
            ElementType::effectiveness(&ElementType::Normal, &ElementType::Ice),
            1.0
        );
    }

    #[test]
    fn battle_stats_follow_the_iv_ev_formula() {
        let pet = sample_pet();
        let stats = pet.calculate_stats(&BattleStats {
            hp: 80,
            attack: 60,
            defense: 70,
            spatk: 90,
            spdef: 85,
            speed: 95,
        });

        assert_eq!(stats.hp, 187);
        assert_eq!(stats.attack, 91);
        assert_eq!(stats.defense, 80);
        assert_eq!(stats.spatk, 115);
        assert_eq!(stats.spdef, 100);
        assert_eq!(stats.speed, 111);
    }
}
