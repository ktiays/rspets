use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::{Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Json},
    routing::{get, patch, post},
};
use std::sync::Arc;
use std::time::Instant;
use tracing::{error, info};

mod store;

pub mod models;
#[allow(dead_code)]
pub mod openapi;

pub use models::*;
pub use store::DbStore;

const DEFAULT_PAGE_SIZE: u32 = 20;
const MAX_PAGE_SIZE: u32 = 100;
const DEFAULT_LEADERBOARD_MIN_BATTLES: u32 = 3;
const DEFAULT_AUTO_BATTLE_TURNS: u32 = 100;
const MAX_AUTO_BATTLE_TURNS: u32 = 200;

type SharedState = Arc<DbStore>;
type ApiError = (StatusCode, Json<ErrorResponse>);
type ApiResult<T> = Result<Json<T>, ApiError>;

fn error_response(
    status: StatusCode,
    code: impl Into<String>,
    error: impl Into<String>,
) -> ApiError {
    (
        status,
        Json(ErrorResponse {
            code: code.into(),
            error: error.into(),
        }),
    )
}

fn map_gacha_error(error: GachaError) -> ApiError {
    match error {
        GachaError::UserNotFound => error_response(
            StatusCode::NOT_FOUND,
            "user_not_found",
            "User was not found.",
        ),
        GachaError::PetLimitReached { limit } => error_response(
            StatusCode::CONFLICT,
            "pet_limit_reached",
            format!("The user already owns the maximum of {limit} pets."),
        ),
        GachaError::CooldownActive { remaining_seconds } => error_response(
            StatusCode::TOO_MANY_REQUESTS,
            "gacha_cooldown",
            format!("Gacha is still on cooldown for {remaining_seconds} more seconds."),
        ),
        GachaError::NotEnoughCoins { required, current } => error_response(
            StatusCode::PAYMENT_REQUIRED,
            "not_enough_pet_coins",
            format!("Not enough Pet Coins. Required: {required}, current balance: {current}."),
        ),
        GachaError::NoTemplatesForRarity(rarity) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "missing_species_templates",
            format!(
                "No species templates are available for rarity '{}'.",
                rarity.as_str()
            ),
        ),
    }
}

fn map_pet_action_error(error: PetActionError) -> ApiError {
    let status = match &error {
        PetActionError::NotFound => StatusCode::NOT_FOUND,
        PetActionError::StrayPet
        | PetActionError::AlreadyHealthy
        | PetActionError::NotEnoughEnergy { .. } => StatusCode::CONFLICT,
        PetActionError::GlobalCooldown { .. }
        | PetActionError::ActionCooldown { .. }
        | PetActionError::DailyExperienceLimitReached => StatusCode::TOO_MANY_REQUESTS,
    };
    error_response(status, error.code(), error.message())
}

fn map_pet_skill_error(error: PetSkillError) -> ApiError {
    match error {
        PetSkillError::PetNotFound => {
            error_response(StatusCode::NOT_FOUND, "pet_not_found", "Pet was not found.")
        }
        PetSkillError::InvalidLoadout => error_response(
            StatusCode::BAD_REQUEST,
            "invalid_skill_loadout",
            "A valid battle loadout must contain between one and four learned skills.",
        ),
        PetSkillError::SkillNotLearned { skill_id } => error_response(
            StatusCode::BAD_REQUEST,
            "skill_not_learned",
            format!("The pet has not learned skill '{skill_id}'."),
        ),
    }
}

fn map_battle_error(error: BattleError) -> ApiError {
    let status = match &error {
        BattleError::BattleNotFound | BattleError::PetNotFound => StatusCode::NOT_FOUND,
        BattleError::SamePet | BattleError::InvalidSkillSelection { .. } => StatusCode::BAD_REQUEST,
        BattleError::StrayPet
        | BattleError::LevelDifferenceTooHigh { .. }
        | BattleError::NotEnoughEnergy { .. }
        | BattleError::NotHealthyEnough { .. }
        | BattleError::NoEquippedSkills { .. }
        | BattleError::BattleFinished => StatusCode::CONFLICT,
        BattleError::BattleCooldown { .. } => StatusCode::TOO_MANY_REQUESTS,
        BattleError::Persistence => StatusCode::INTERNAL_SERVER_ERROR,
    };
    error_response(status, error.code(), error.message())
}

// ============================================================================
// User Handlers
// ============================================================================

async fn create_user(
    State(state): State<SharedState>,
    Json(payload): Json<CreateUserRequest>,
) -> (StatusCode, Json<User>) {
    let user = state.create_user(payload.name).await;
    (StatusCode::CREATED, Json(user))
}

async fn list_users(State(state): State<SharedState>) -> Json<Vec<User>> {
    Json(state.list_users().await)
}

async fn get_user(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<User>, StatusCode> {
    state
        .get_user(&id)
        .await
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn update_user(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateUserRequest>,
) -> Result<Json<User>, StatusCode> {
    state
        .update_user(&id, payload.name)
        .await
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn delete_user(State(state): State<SharedState>, Path(id): Path<String>) -> StatusCode {
    if state.delete_user(&id).await {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

// ============================================================================
// Pet Handlers
// ============================================================================

async fn gacha_pet(
    State(state): State<SharedState>,
    Json(payload): Json<GachaRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let result = state
        .gacha_pet(&payload.user_id)
        .await
        .map_err(map_gacha_error)?;
    Ok((StatusCode::CREATED, Json(result)))
}

async fn list_pets(State(state): State<SharedState>) -> Json<Vec<Pet>> {
    Json(state.list_pets(true).await)
}

async fn list_strays(State(state): State<SharedState>) -> Json<Vec<Pet>> {
    Json(
        state
            .list_pets(true)
            .await
            .into_iter()
            .filter(|pet| pet.is_stray)
            .collect(),
    )
}

async fn get_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> Result<Json<Pet>, StatusCode> {
    state
        .get_pet(&id)
        .await
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn delete_pet(State(state): State<SharedState>, Path(id): Path<String>) -> StatusCode {
    if state.delete_pet(&id).await {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn adopt_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(payload): Json<AdoptPetRequest>,
) -> Result<Json<Pet>, StatusCode> {
    state
        .adopt_pet(&id, &payload.user_id)
        .await
        .map(Json)
        .ok_or(StatusCode::BAD_REQUEST)
}

async fn transfer_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(payload): Json<TransferPetRequest>,
) -> Result<Json<Pet>, StatusCode> {
    state
        .transfer_pet(&id, &payload.target_user_id)
        .await
        .map(Json)
        .ok_or(StatusCode::BAD_REQUEST)
}

async fn pet_status(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetStatusResponse> {
    let pet = state.get_pet(&id).await.ok_or_else(|| {
        error_response(StatusCode::NOT_FOUND, "pet_not_found", "Pet was not found.")
    })?;

    let last_interaction = chrono::DateTime::parse_from_rfc3339(pet.last_interaction_time())
        .map_err(|_| {
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid_timestamp",
                "Failed to parse the pet interaction timestamp.",
            )
        })?
        .with_timezone(&chrono::Utc);

    let battle_stats = state.battle_stats_for_pet(&pet).await;
    let species_trait = state.species_trait_for_pet(&pet).await;

    Ok(Json(PetStatusResponse {
        mood: pet.mood().to_string(),
        hours_since_last_interaction: (chrono::Utc::now() - last_interaction).num_hours(),
        next_level_experience: (pet.level * 100 - pet.experience).max(0),
        species_trait,
        battle_stats,
        pet,
    }))
}

async fn pet_leaderboard(State(state): State<SharedState>) -> Json<Vec<Pet>> {
    let mut pets = state.list_pets(true).await;
    pets.sort_by(|left, right| {
        right
            .level
            .cmp(&left.level)
            .then(right.experience.cmp(&left.experience))
    });
    Json(pets)
}

async fn pet_next_actions(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<NextActionsResponse> {
    state
        .next_actions(&id)
        .await
        .map(Json)
        .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "pet_not_found", "Pet was not found."))
}

async fn pet_battle_history(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Query(query): Query<BattleHistoryQuery>,
) -> ApiResult<PetBattleHistoryResponse> {
    let limit = query
        .limit
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);
    state
        .pet_battle_history(&id, limit, query.offset.unwrap_or(0))
        .await
        .map(Json)
        .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "pet_not_found", "Pet was not found."))
}

async fn feed_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetInteractionResponse> {
    state
        .feed_pet(&id)
        .await
        .map(Json)
        .map_err(map_pet_action_error)
}

async fn play_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetInteractionResponse> {
    state
        .play_pet(&id)
        .await
        .map(Json)
        .map_err(map_pet_action_error)
}

async fn sleep_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetInteractionResponse> {
    state
        .sleep_pet(&id)
        .await
        .map(Json)
        .map_err(map_pet_action_error)
}

async fn groom_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetInteractionResponse> {
    state
        .groom_pet(&id)
        .await
        .map(Json)
        .map_err(map_pet_action_error)
}

async fn train_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetInteractionResponse> {
    state
        .train_pet(&id)
        .await
        .map(Json)
        .map_err(map_pet_action_error)
}

async fn heal_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetInteractionResponse> {
    state
        .heal_pet(&id)
        .await
        .map(Json)
        .map_err(map_pet_action_error)
}

async fn explore_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetInteractionResponse> {
    state
        .explore_pet(&id)
        .await
        .map(Json)
        .map_err(map_pet_action_error)
}

async fn rename_pet(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(payload): Json<RenamePetRequest>,
) -> Result<Json<Pet>, StatusCode> {
    state
        .rename_pet(&id, payload.name)
        .await
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn pet_skills(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<PetSkillsResponse> {
    let skills = state.list_pet_skills(&id).await.ok_or_else(|| {
        error_response(StatusCode::NOT_FOUND, "pet_not_found", "Pet was not found.")
    })?;

    Ok(Json(PetSkillsResponse { pet_id: id, skills }))
}

async fn equip_pet_skills(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(payload): Json<EquipSkillsRequest>,
) -> ApiResult<PetSkillsResponse> {
    let skills = state
        .set_equipped_skills(&id, &payload.skill_ids)
        .await
        .map_err(map_pet_skill_error)?;

    Ok(Json(PetSkillsResponse { pet_id: id, skills }))
}

// ============================================================================
// Battle Handlers
// ============================================================================

async fn create_battle(
    State(state): State<SharedState>,
    Json(payload): Json<CreateBattleRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let battle = state
        .create_battle(&payload.challenger_pet_id, &payload.defender_pet_id)
        .await
        .map_err(map_battle_error)?;
    Ok((StatusCode::CREATED, Json(battle)))
}

async fn get_battle(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> ApiResult<BattleView> {
    let battle = state.get_battle(&id).await.ok_or_else(|| {
        error_response(
            StatusCode::NOT_FOUND,
            "battle_not_found",
            "Battle was not found.",
        )
    })?;
    Ok(Json(battle))
}

async fn resolve_battle_turn(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    Json(payload): Json<ResolveBattleTurnRequest>,
) -> ApiResult<BattleView> {
    let battle = state
        .resolve_battle_turn(
            &id,
            &payload.challenger_skill_id,
            &payload.defender_skill_id,
        )
        .await
        .map_err(map_battle_error)?;
    Ok(Json(battle))
}

async fn auto_resolve_battle(
    State(state): State<SharedState>,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<AutoBattleResponse> {
    // The body is optional; clients often send an empty one with a JSON content type.
    let request = if body.iter().all(u8::is_ascii_whitespace) {
        AutoBattleRequest::default()
    } else {
        serde_json::from_slice::<AutoBattleRequest>(&body).map_err(|error| {
            error_response(
                StatusCode::BAD_REQUEST,
                "invalid_request_body",
                format!("The request body is not valid: {error}."),
            )
        })?
    };
    let max_turns = request
        .max_turns
        .unwrap_or(DEFAULT_AUTO_BATTLE_TURNS)
        .clamp(1, MAX_AUTO_BATTLE_TURNS);
    state
        .auto_resolve_battle(&id, max_turns)
        .await
        .map(Json)
        .map_err(map_battle_error)
}

async fn battle_leaderboard(
    State(state): State<SharedState>,
    Query(query): Query<BattleLeaderboardQuery>,
) -> Json<Vec<BattleLeaderboardEntry>> {
    let limit = query
        .limit
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);
    let min_battles = query
        .min_battles
        .unwrap_or(DEFAULT_LEADERBOARD_MIN_BATTLES)
        .max(1);
    Json(state.battle_leaderboard(limit, min_battles).await)
}

// ============================================================================
// Server Startup
// ============================================================================

async fn log_request(request: Request<Body>, next: Next) -> impl IntoResponse {
    let method = request.method().clone();
    let uri = request.uri().clone();
    let started_at = Instant::now();

    let response = next.run(request).await;
    let status = response.status();
    let elapsed_ms = started_at.elapsed().as_millis();

    info!("[http] {} {} -> {} ({}ms)", method, uri, status, elapsed_ms);

    response
}

fn build_router(store: SharedState) -> Router {
    Router::new()
        .route("/users", post(create_user).get(list_users))
        .route(
            "/users/{id}",
            get(get_user).patch(update_user).delete(delete_user),
        )
        .route("/pets", get(list_pets))
        .route("/pets/gacha", post(gacha_pet))
        .route("/pets/strays", get(list_strays))
        .route("/pets/leaderboard", get(pet_leaderboard))
        .route("/pets/{id}", get(get_pet).delete(delete_pet))
        .route("/pets/{id}/adopt", post(adopt_pet))
        .route("/pets/{id}/transfer", post(transfer_pet))
        .route("/pets/{id}/status", get(pet_status))
        .route("/pets/{id}/next-actions", get(pet_next_actions))
        .route("/pets/{id}/battles", get(pet_battle_history))
        .route("/pets/{id}/skills", get(pet_skills))
        .route("/pets/{id}/skills/equipment", patch(equip_pet_skills))
        .route("/pets/{id}/feed", post(feed_pet))
        .route("/pets/{id}/play", post(play_pet))
        .route("/pets/{id}/sleep", post(sleep_pet))
        .route("/pets/{id}/groom", post(groom_pet))
        .route("/pets/{id}/train", post(train_pet))
        .route("/pets/{id}/heal", post(heal_pet))
        .route("/pets/{id}/explore", post(explore_pet))
        .route("/pets/{id}/rename", patch(rename_pet))
        .route("/battles", post(create_battle))
        .route("/battles/leaderboard", get(battle_leaderboard))
        .route("/battles/{id}", get(get_battle))
        .route("/battles/{id}/turn", post(resolve_battle_turn))
        .route("/battles/{id}/auto", post(auto_resolve_battle))
        .layer(middleware::from_fn(log_request))
        .with_state(store)
}

pub async fn run_http_server(port: u16) {
    let address = format!("0.0.0.0:{port}");
    let store = Arc::new(DbStore::new());

    if let Err(init_error) = store.init().await {
        error!("[http] failed to initialize database: {}", init_error);
        std::process::exit(1);
    }

    let app = build_router(store);

    let listener = tokio::net::TcpListener::bind(&address)
        .await
        .expect("failed to bind HTTP listener");
    info!("[http] pet server listening on http://{}", address);
    axum::serve(listener, app)
        .await
        .expect("HTTP server failed");
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn request(
        port: u16,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> (u16, serde_json::Value) {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let mut head =
            format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
        if let Some(body) = body {
            head.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).await.unwrap();
        if let Some(body) = body {
            stream.write_all(body.as_bytes()).await.unwrap();
        }
        let mut raw = String::new();
        stream.read_to_string(&mut raw).await.unwrap();
        let (headers, body) = raw.split_once("\r\n\r\n").unwrap();
        let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
        // The server may use chunked encoding; keep only the JSON payload.
        let start = body.find(['{', '[']).unwrap_or(body.len());
        let end = body.rfind(['}', ']']).map_or(start, |index| index + 1);
        let json = serde_json::from_str(&body[start..end]).unwrap_or(serde_json::Value::Null);
        (status, json)
    }

    #[tokio::test]
    async fn new_pet_endpoints_are_routed_and_validated() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(DbStore::new_in_dir(dir.path().to_path_buf()));
        store.init().await.unwrap();
        let alice = store.create_user("Alice".to_string()).await;
        let bob = store.create_user("Bob".to_string()).await;
        let pebble = store
            .create_pet_from_template("Pebble".to_string(), "normal_001", &alice.id)
            .await
            .unwrap();
        let stone = store
            .create_pet_from_template("Stone".to_string(), "normal_001", &bob.id)
            .await
            .unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, build_router(store)).await.unwrap();
        });

        let (status, body) = request(
            port,
            "GET",
            &format!("/pets/{}/next-actions", pebble.id),
            None,
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(body["pet_id"], pebble.id);
        assert_eq!(body["actions"].as_array().unwrap().len(), 7);
        assert_eq!(body["battle"]["ready"], true);
        let (status, body) = request(port, "GET", "/pets/missing/next-actions", None).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (404, Some("pet_not_found"))
        );

        let (status, body) = request(
            port,
            "POST",
            "/battles",
            Some(&format!(
                r#"{{"challenger_pet_id":"{}","defender_pet_id":"{}"}}"#,
                pebble.id, stone.id
            )),
        )
        .await;
        assert_eq!(status, 201);
        let battle_id = body["battle"]["id"].as_str().unwrap().to_string();

        // The optional body may be absent, empty JSON, or carry a turn limit.
        let (status, body) = request(
            port,
            "POST",
            &format!("/battles/{battle_id}/auto"),
            Some(r#"{"max_turns":1}"#),
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(body["turns_played"], 1);
        assert_eq!(body["stop_reason"], "turn_limit");
        assert_eq!(body["state"]["is_finished"], false);
        assert_eq!(
            body["battle"]["id"],
            battle_id.as_str(),
            "the battle view is flattened into the response"
        );

        let (status, body) =
            request(port, "POST", &format!("/battles/{battle_id}/auto"), None).await;
        assert_eq!(
            status, 200,
            "a missing body should use the defaults: {body}"
        );
        assert_eq!(body["stop_reason"], "finished");

        let (status, body) = request(
            port,
            "POST",
            &format!("/battles/{battle_id}/auto"),
            Some("not json"),
        )
        .await;
        assert_eq!(
            (status, body["code"].as_str()),
            (400, Some("invalid_request_body"))
        );
        let (status, body) = request(
            port,
            "POST",
            &format!("/battles/{battle_id}/auto"),
            Some(""),
        )
        .await;
        assert_eq!(
            (status, body["code"].as_str()),
            (409, Some("battle_finished"))
        );
        let (status, body) = request(port, "POST", "/battles/missing/auto", None).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (404, Some("battle_not_found"))
        );

        let (status, body) = request(
            port,
            "GET",
            &format!("/pets/{}/battles?limit=5", pebble.id),
            None,
        )
        .await;
        assert_eq!(status, 200);
        assert_eq!(body["record"]["total_battles"], 1);
        assert_eq!(body["record"]["finished_battles"], 1);
        assert_eq!(body["battles"][0]["battle_id"], battle_id.as_str());
        let (status, _) = request(port, "GET", "/pets/missing/battles", None).await;
        assert_eq!(status, 404);

        // `/battles/leaderboard` must not be captured by `/battles/{id}`.
        let (status, body) = request(port, "GET", "/battles/leaderboard?min_battles=1", None).await;
        assert_eq!(status, 200);
        assert_eq!(body.as_array().unwrap().len(), 2);
        assert_eq!(body[0]["rank"], 1);
        let (status, body) = request(port, "GET", "/battles/leaderboard", None).await;
        assert_eq!(status, 200);
        assert!(
            body.as_array().unwrap().is_empty(),
            "the default minimum is three battles"
        );
        let (status, _) = request(port, "GET", "/battles/leaderboard?limit=abc", None).await;
        assert_eq!(status, 400);
    }
}
