use crate::http_server::models::*;
use std::fs;
use std::path::Path;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "rspets Pet Simulation API",
        version = env!("CARGO_PKG_VERSION"),
        description = "Machine-readable contract for the HTTP API exposed by rspets."
    ),
    servers(
        (url = "http://localhost:3000", description = "Default local rspets pet API server")
    ),
    paths(
        create_user,
        list_users,
        get_user,
        update_user,
        delete_user,
        gacha_pet,
        list_pets,
        list_stray_pets,
        list_pet_leaderboard,
        get_pet,
        delete_pet,
        adopt_pet,
        transfer_pet,
        get_pet_status,
        get_pet_next_actions,
        list_pet_battles,
        list_pet_skills,
        replace_pet_skill_equipment,
        feed_pet,
        play_pet,
        sleep_pet,
        groom_pet,
        train_pet,
        heal_pet,
        explore_pet,
        rename_pet,
        create_battle,
        get_battle,
        resolve_battle_turn,
        auto_resolve_battle,
        list_battle_leaderboard
    ),
    components(schemas(
        ActionBlocker,
        AdoptPetRequest,
        AutoBattleRequest,
        AutoBattleResponse,
        AutoBattleStopReason,
        Battle,
        BattleLeaderboardEntry,
        BattleReadiness,
        BattleRecord,
        BattleSummary,
        BattlePetState,
        BattleRuntimeState,
        BattleStat,
        BattleStats,
        BattleTurnEvent,
        BattleTurnLog,
        BattleView,
        CreateBattleRequest,
        CreateUserRequest,
        EffectTarget,
        ElementType,
        EquipSkillsRequest,
        ErrorResponse,
        GachaRequest,
        GachaResponse,
        NextActionsResponse,
        Pet,
        PetActionAdvice,
        PetBattleHistoryResponse,
        PetInteractionResponse,
        PetSkillDetail,
        PetSkillsResponse,
        PetStatusResponse,
        Rarity,
        RenamePetRequest,
        ResolveBattleTurnRequest,
        Skill,
        SkillCategory,
        SkillEffect,
        SkillEffectKind,
        SkillLearnEntry,
        SpeciesTemplate,
        StatStages,
        StatusCondition,
        TransferPetRequest,
        UpdateUserRequest,
        User,
        UserResource
    )),
    tags(
        (name = "Users"),
        (name = "Pets"),
        (name = "Pet Skills"),
        (name = "Pet Interactions"),
        (name = "Battles")
    )
)]
struct ApiDoc;

pub fn openapi() -> utoipa::openapi::OpenApi {
    ApiDoc::openapi()
}

pub fn openapi_json_pretty() -> String {
    let json = serde_json::to_string_pretty(&openapi()).expect("OpenAPI spec should serialize");
    format!("{json}\n")
}

pub fn write_openapi_json(workspace_root: &Path, out_dir: &Path) {
    let contents = openapi_json_pretty();
    write_if_changed(&workspace_root.join("openapi.json"), &contents);
    write_if_changed(&out_dir.join("openapi.json"), &contents);
}

fn write_if_changed(path: &Path, contents: &str) {
    if fs::read_to_string(path).is_ok_and(|current| current == contents) {
        return;
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("failed to create OpenAPI output directory");
    }
    fs::write(path, contents).expect("failed to write OpenAPI output");
}

#[utoipa::path(
    post,
    path = "/users",
    operation_id = "createUser",
    tag = "Users",
    request_body = CreateUserRequest,
    responses((status = 201, description = "Created user.", body = User))
)]
fn create_user() {}

#[utoipa::path(
    get,
    path = "/users",
    operation_id = "listUsers",
    tag = "Users",
    responses((status = 200, description = "Users.", body = [User]))
)]
fn list_users() {}

#[utoipa::path(
    get,
    path = "/users/{id}",
    operation_id = "getUser",
    tag = "Users",
    params(("id" = String, Path, description = "User identifier.")),
    responses(
        (status = 200, description = "User.", body = User),
        (status = 404, description = "User was not found.")
    )
)]
fn get_user() {}

#[utoipa::path(
    patch,
    path = "/users/{id}",
    operation_id = "updateUser",
    tag = "Users",
    params(("id" = String, Path, description = "User identifier.")),
    request_body = UpdateUserRequest,
    responses(
        (status = 200, description = "Updated user.", body = User),
        (status = 404, description = "User was not found.")
    )
)]
fn update_user() {}

#[utoipa::path(
    delete,
    path = "/users/{id}",
    operation_id = "deleteUser",
    tag = "Users",
    params(("id" = String, Path, description = "User identifier.")),
    responses(
        (status = 204, description = "User was deleted."),
        (status = 404, description = "User was not found.")
    )
)]
fn delete_user() {}

#[utoipa::path(
    post,
    path = "/pets/gacha",
    operation_id = "gachaPet",
    tag = "Pets",
    request_body = GachaRequest,
    responses(
        (status = 201, description = "Gacha result.", body = GachaResponse),
        (status = 402, description = "The user does not have enough Pet Coins.", body = ErrorResponse),
        (status = 404, description = "User was not found.", body = ErrorResponse),
        (status = 409, description = "The user already owns the maximum number of pets.", body = ErrorResponse),
        (status = 429, description = "Gacha is still on cooldown.", body = ErrorResponse),
        (status = 500, description = "Species templates are not available for the selected rarity.", body = ErrorResponse)
    )
)]
fn gacha_pet() {}

#[utoipa::path(
    get,
    path = "/pets",
    operation_id = "listPets",
    tag = "Pets",
    responses((status = 200, description = "Pets.", body = [Pet]))
)]
fn list_pets() {}

#[utoipa::path(
    get,
    path = "/pets/strays",
    operation_id = "listStrayPets",
    tag = "Pets",
    responses((status = 200, description = "Stray pets.", body = [Pet]))
)]
fn list_stray_pets() {}

#[utoipa::path(
    get,
    path = "/pets/leaderboard",
    operation_id = "listPetLeaderboard",
    tag = "Pets",
    responses((status = 200, description = "Ranked pets.", body = [Pet]))
)]
fn list_pet_leaderboard() {}

#[utoipa::path(
    get,
    path = "/pets/{id}",
    operation_id = "getPet",
    tag = "Pets",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Pet.", body = Pet),
        (status = 404, description = "Pet was not found.")
    )
)]
fn get_pet() {}

#[utoipa::path(
    delete,
    path = "/pets/{id}",
    operation_id = "deletePet",
    tag = "Pets",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 204, description = "Pet was deleted."),
        (status = 404, description = "Pet was not found.")
    )
)]
fn delete_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/adopt",
    operation_id = "adoptPet",
    tag = "Pets",
    params(("id" = String, Path, description = "Pet identifier.")),
    request_body = AdoptPetRequest,
    responses(
        (status = 200, description = "Adopted pet.", body = Pet),
        (status = 400, description = "The pet cannot be adopted by the requested user.")
    )
)]
fn adopt_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/transfer",
    operation_id = "transferPet",
    tag = "Pets",
    params(("id" = String, Path, description = "Pet identifier.")),
    request_body = TransferPetRequest,
    responses(
        (status = 200, description = "Transferred pet.", body = Pet),
        (status = 400, description = "The pet cannot be transferred to the requested user.")
    )
)]
fn transfer_pet() {}

#[utoipa::path(
    get,
    path = "/pets/{id}/status",
    operation_id = "getPetStatus",
    tag = "Pets",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Pet status.", body = PetStatusResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 500, description = "A persisted timestamp could not be parsed.", body = ErrorResponse)
    )
)]
fn get_pet_status() {}

#[utoipa::path(
    get,
    path = "/pets/{id}/next-actions",
    operation_id = "getPetNextActions",
    tag = "Pets",
    description = "Evaluates every interaction against the pet's current state. `available` follows the same rules as the matching action endpoint. `recommended` marks available actions the pet's state calls for, ordered by `priority` (1 first). Growth actions (train, explore) are only recommended once care needs are met and the pet has spare energy. When nothing is recommended, `next_available_in_seconds` gives the soonest time a needed action unlocks.",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Available actions, recommendations, and cooldowns.", body = NextActionsResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse)
    )
)]
fn get_pet_next_actions() {}

#[utoipa::path(
    get,
    path = "/pets/{id}/battles",
    operation_id = "listPetBattles",
    tag = "Battles",
    description = "Lists the battles a pet took part in, newest first, together with its overall win/loss record. Battles that never finished count as `in_progress` and are excluded from the win rate.",
    params(("id" = String, Path, description = "Pet identifier."), BattleHistoryQuery),
    responses(
        (status = 200, description = "Battle record and history.", body = PetBattleHistoryResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse)
    )
)]
fn list_pet_battles() {}

#[utoipa::path(
    get,
    path = "/pets/{id}/skills",
    operation_id = "listPetSkills",
    tag = "Pet Skills",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Pet skills.", body = PetSkillsResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse)
    )
)]
fn list_pet_skills() {}

#[utoipa::path(
    patch,
    path = "/pets/{id}/skills/equipment",
    operation_id = "replacePetSkillEquipment",
    tag = "Pet Skills",
    params(("id" = String, Path, description = "Pet identifier.")),
    request_body = EquipSkillsRequest,
    responses(
        (status = 200, description = "Updated pet skills.", body = PetSkillsResponse),
        (status = 400, description = "The requested skill loadout is invalid.", body = ErrorResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse)
    )
)]
fn replace_pet_skill_equipment() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/feed",
    operation_id = "feedPet",
    tag = "Pet Interactions",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Interaction result.", body = PetInteractionResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 409, description = "The interaction is not allowed for the pet's current state.", body = ErrorResponse),
        (status = 429, description = "The pet is still on an interaction cooldown.", body = ErrorResponse)
    )
)]
fn feed_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/play",
    operation_id = "playPet",
    tag = "Pet Interactions",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Interaction result.", body = PetInteractionResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 409, description = "The interaction is not allowed for the pet's current state.", body = ErrorResponse),
        (status = 429, description = "The pet is still on an interaction cooldown.", body = ErrorResponse)
    )
)]
fn play_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/sleep",
    operation_id = "sleepPet",
    tag = "Pet Interactions",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Interaction result.", body = PetInteractionResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 409, description = "The interaction is not allowed for the pet's current state.", body = ErrorResponse),
        (status = 429, description = "The pet is still on an interaction cooldown.", body = ErrorResponse)
    )
)]
fn sleep_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/groom",
    operation_id = "groomPet",
    tag = "Pet Interactions",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Interaction result.", body = PetInteractionResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 409, description = "The interaction is not allowed for the pet's current state.", body = ErrorResponse),
        (status = 429, description = "The pet is still on an interaction cooldown.", body = ErrorResponse)
    )
)]
fn groom_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/train",
    operation_id = "trainPet",
    tag = "Pet Interactions",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Interaction result.", body = PetInteractionResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 409, description = "The interaction is not allowed for the pet's current state.", body = ErrorResponse),
        (status = 429, description = "The pet is still on an interaction cooldown.", body = ErrorResponse)
    )
)]
fn train_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/heal",
    operation_id = "healPet",
    tag = "Pet Interactions",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Interaction result.", body = PetInteractionResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 409, description = "The interaction is not allowed for the pet's current state.", body = ErrorResponse),
        (status = 429, description = "The pet is still on an interaction cooldown.", body = ErrorResponse)
    )
)]
fn heal_pet() {}

#[utoipa::path(
    post,
    path = "/pets/{id}/explore",
    operation_id = "explorePet",
    tag = "Pet Interactions",
    params(("id" = String, Path, description = "Pet identifier.")),
    responses(
        (status = 200, description = "Interaction result.", body = PetInteractionResponse),
        (status = 404, description = "Pet was not found.", body = ErrorResponse),
        (status = 409, description = "The interaction is not allowed for the pet's current state.", body = ErrorResponse),
        (status = 429, description = "The pet is still on an interaction cooldown.", body = ErrorResponse)
    )
)]
fn explore_pet() {}

#[utoipa::path(
    patch,
    path = "/pets/{id}/rename",
    operation_id = "renamePet",
    tag = "Pets",
    params(("id" = String, Path, description = "Pet identifier.")),
    request_body = RenamePetRequest,
    responses(
        (status = 200, description = "Renamed pet.", body = Pet),
        (status = 404, description = "Pet was not found.")
    )
)]
fn rename_pet() {}

#[utoipa::path(
    post,
    path = "/battles",
    operation_id = "createBattle",
    tag = "Battles",
    request_body = CreateBattleRequest,
    responses(
        (status = 201, description = "Created battle.", body = BattleView),
        (status = 400, description = "The battle request is invalid.", body = ErrorResponse),
        (status = 404, description = "A requested pet was not found.", body = ErrorResponse),
        (status = 409, description = "The pets are not eligible to battle.", body = ErrorResponse),
        (status = 429, description = "A pet is still on battle cooldown.", body = ErrorResponse),
        (status = 500, description = "A persistence error occurred while creating the battle.", body = ErrorResponse)
    )
)]
fn create_battle() {}

#[utoipa::path(
    get,
    path = "/battles/{id}",
    operation_id = "getBattle",
    tag = "Battles",
    params(("id" = String, Path, description = "Battle identifier.")),
    responses(
        (status = 200, description = "Battle.", body = BattleView),
        (status = 404, description = "Battle was not found.", body = ErrorResponse)
    )
)]
fn get_battle() {}

#[utoipa::path(
    post,
    path = "/battles/{id}/turn",
    operation_id = "resolveBattleTurn",
    tag = "Battles",
    params(("id" = String, Path, description = "Battle identifier.")),
    request_body = ResolveBattleTurnRequest,
    responses(
        (status = 200, description = "Resolved battle state.", body = BattleView),
        (status = 400, description = "The skill selection is invalid.", body = ErrorResponse),
        (status = 404, description = "Battle or pet was not found.", body = ErrorResponse),
        (status = 409, description = "The battle has already finished.", body = ErrorResponse),
        (status = 500, description = "A persistence error occurred while resolving the battle.", body = ErrorResponse)
    )
)]
fn resolve_battle_turn() {}

#[utoipa::path(
    post,
    path = "/battles/{id}/auto",
    operation_id = "autoResolveBattle",
    tag = "Battles",
    description = "Plays the battle forward with server-side skill selection for both pets, using the same turn resolution, persistence, and rewards as `/battles/{id}/turn`. Each turn a pet picks the equipped skill with the best expected damage plus secondary-effect value. The request body is optional.",
    params(("id" = String, Path, description = "Battle identifier.")),
    request_body = Option<AutoBattleRequest>,
    responses(
        (status = 200, description = "Battle state after auto-play. `stop_reason` says why play stopped.", body = AutoBattleResponse),
        (status = 404, description = "Battle or pet was not found.", body = ErrorResponse),
        (status = 409, description = "The battle has already finished or a pet has no equipped skills.", body = ErrorResponse),
        (status = 500, description = "A persistence error occurred while resolving the battle.", body = ErrorResponse)
    )
)]
fn auto_resolve_battle() {}

#[utoipa::path(
    get,
    path = "/battles/leaderboard",
    operation_id = "listBattleLeaderboard",
    tag = "Battles",
    description = "Ranks pets by win rate over finished battles, then by number of finished battles, then by level. Pets with fewer than `min_battles` finished battles are left out.",
    params(BattleLeaderboardQuery),
    responses((status = 200, description = "Ranked pets.", body = [BattleLeaderboardEntry]))
)]
fn list_battle_leaderboard() {}
