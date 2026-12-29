# API Reference

## Base URL And Runtime Port

The `openapi.json` server URL `http://localhost:3000` is only the default local server. At runtime, `rspets` binds the Pet Simulation API to the `pet_server_port` value loaded from the startup configuration, falling back to `3000` when no value is configured. Clients should combine the configured host/port with the paths below rather than treating the OpenAPI server URL as authoritative for every deployment.

All paths below are implemented in `src/http_server/mod.rs` and appear once in the OpenAPI contract.

## Error Shapes

Routes returning `ErrorResponse` use:

```json
{ "code": "machine_readable_code", "error": "Human readable message." }
```

Some legacy-style CRUD routes return only bare HTTP status codes for errors. Those routes are called out explicitly.

## Users

### `createUser` - `POST /users`

Request body: `CreateUserRequest`.

```json
{ "name": "Alice" }
```

Success: `201 Created` with `User`. The implementation creates a UUID and RFC 3339 `created_at`; there is no name validation and no duplicate-name check.

Errors: none declared by OpenAPI and none mapped by the handler.

### `listUsers` - `GET /users`

Success: `200 OK` with `User[]`, ordered by `created_at`.

Errors: none declared.

### `getUser` - `GET /users/{id}`

Success: `200 OK` with `User`.

Errors: bare `404 Not Found`, not `ErrorResponse`.

### `updateUser` - `PATCH /users/{id}`

Request body: `UpdateUserRequest`.

Success: `200 OK` with updated `User`.

Errors: bare `404 Not Found`, not `ErrorResponse`, when no row is updated.

### `deleteUser` - `DELETE /users/{id}`

Success: `204 No Content`. Before deleting the user row, the implementation marks that user's pets as strays by setting `owner_id = NULL` and `is_stray = 1`.

Errors: bare `404 Not Found`, not `ErrorResponse`, when the user does not exist.

## Pets

### `listPets` - `GET /pets`

Success: `200 OK` with `Pet[]`, including owned and stray pets, ordered by `adopted_at`.

Implementation note: returned pets have offline decay and daily reset applied in memory. This endpoint does not persist those recalculated values.

### `gachaPet` - `POST /pets/gacha`

Request body: `GachaRequest`.

```json
{ "user_id": "user-uuid" }
```

Success: `201 Created` with `GachaResponse`. The first roll for a user is free. Later rolls cost 50 Pet Coins. New species create and return a `Pet`; duplicate species return `pet: null` and refund 10 Pet Coins.

Errors: `ErrorResponse`.

- `404 user_not_found`: requested user does not exist.
- `409 pet_limit_reached`: user already owns 15 pets.
- `429 gacha_cooldown`: user's last gacha roll was less than 10 minutes ago.
- `402 not_enough_pet_coins`: paid roll requested with fewer than 50 Pet Coins.
- `500 missing_species_templates`: rarity was drawn but no template exists for that rarity.

### `listPetLeaderboard` - `GET /pets/leaderboard`

Success: `200 OK` with `Pet[]`, including owned and stray pets, sorted by descending `level` and then descending `experience`.

Implementation note: the source list applies in-memory decay and daily reset before sorting.

### `listStrayPets` - `GET /pets/strays`

Success: `200 OK` with `Pet[]` filtered to `is_stray = true`.

Implementation note: this is filtered after the same in-memory list behavior as `GET /pets`.

### `getPet` - `GET /pets/{id}`

Success: `200 OK` with `Pet`.

Errors: bare `404 Not Found`, not `ErrorResponse`.

Implementation note: returned data applies offline decay and daily reset in memory; this read does not persist those values.

### `deletePet` - `DELETE /pets/{id}`

Success: `204 No Content`. Deletes the pet row.

Errors: bare `404 Not Found`, not `ErrorResponse`.

### `adoptPet` - `POST /pets/{id}/adopt`

Request body: `AdoptPetRequest`.

```json
{ "user_id": "user-uuid" }
```

Success: `200 OK` with `Pet`. The pet must currently be a stray. Adoption sets `owner_id`, clears `is_stray`, updates `adopted_at`, and clears `last_interacted_at`.

Errors: bare `400 Bad Request`, not `ErrorResponse`, when the user does not exist, the pet does not exist, or the pet is not a stray.

### `transferPet` - `POST /pets/{id}/transfer`

Request body: `TransferPetRequest`.

```json
{ "target_user_id": "user-uuid" }
```

Success: `200 OK` with `Pet`. The pet must already be owned and not stray; only `owner_id` changes.

Errors: bare `400 Bad Request`, not `ErrorResponse`, when the target user does not exist, the pet does not exist, or the pet is stray/unowned.

### `getPetStatus` - `GET /pets/{id}/status`

Success: `200 OK` with `PetStatusResponse`, including the decayed/reset `pet`, mood, hours since the last interaction, next-level experience, species trait, and calculated battle stats when the pet has a valid species template.

Errors: `ErrorResponse`.

- `404 pet_not_found`: pet does not exist.
- `500 invalid_timestamp`: `adopted_at` or `last_interacted_at` could not be parsed as RFC 3339.

### `renamePet` - `PATCH /pets/{id}/rename`

Request body: `RenamePetRequest`.

```json
{ "name": "New Name" }
```

Success: `200 OK` with `Pet`. The implementation stores the provided string as-is.

Errors: bare `404 Not Found`, not `ErrorResponse`.

## Pet Interactions

All interaction endpoints return `200 OK` with `PetInteractionResponse` on success and `ErrorResponse` on mapped failures. They require an owned, non-stray pet. All successful interactions update `last_interacted_at` and persist the changed pet state.

Shared interaction errors:

- `404 pet_not_found`: pet does not exist.
- `409 stray_pet`: pet has no owner or is marked stray.
- `409 not_enough_energy`: action requires more energy than the pet has.
- `409 already_healthy`: `heal` was requested while health is at least 90.
- `429 global_interaction_cooldown`: less than 2 minutes since any interaction.
- `429 {action}_cooldown`: action-specific cooldown is still active.
- `429 daily_experience_limit_reached`: XP-granting action has no remaining daily XP budget.

### `feedPet` - `POST /pets/{id}/feed`

Success effects: hunger `+25`, health `+5`, energy `+5`, each capped by its maximum. No XP gain and no action-specific cooldown.

### `playPet` - `POST /pets/{id}/play`

Success effects: happiness `+20`, energy `-15`, hunger `-10`, and 10 XP. Requires at least 15 energy. The play cooldown is 5 minutes.

### `sleepPet` - `POST /pets/{id}/sleep`

Success effects: energy `+30 + level * 2`, health `+5`, hunger `-5`. No XP gain and no action-specific cooldown.

### `groomPet` - `POST /pets/{id}/groom`

Success effects: cleanliness becomes 100, happiness `+10`, health `+5`, and 5 XP. The groom cooldown is 10 minutes.

### `trainPet` - `POST /pets/{id}/train`

Success effects: 20 XP, energy `-20`, hunger `-10`, happiness `+5`. Requires at least 20 energy. The train cooldown is 10 minutes.

### `healPet` - `POST /pets/{id}/heal`

Success effects: health `+30`, energy `-10`, hunger `-5`. The action is rejected when health is at least 90. No XP gain and no action-specific cooldown.

### `explorePet` - `POST /pets/{id}/explore`

Success effects: 15 to 25 XP, energy `-25`, hunger `-10`, cleanliness `-10`, plus a random event. A hidden trail event adds happiness `+15`; a rough terrain event reduces health by 10. Requires at least 30 energy. The explore cooldown is 15 minutes.

## Pet Skills

### `listPetSkills` - `GET /pets/{id}/skills`

Success: `200 OK` with `PetSkillsResponse`.

Implementation note: before listing, the store synchronizes learned skills from the pet's species template and current level. This can insert `pet_skills` rows and auto-fill equipment slots.

Errors: `ErrorResponse`.

- `404 pet_not_found`: pet does not exist.

### `replacePetSkillEquipment` - `PATCH /pets/{id}/skills/equipment`

Request body: `EquipSkillsRequest`.

```json
{ "skill_ids": ["normal_tackle", "fire_ember_claw"] }
```

Success: `200 OK` with `PetSkillsResponse`. The requested loadout replaces existing equipment.

Rules: skill IDs must be learned by the pet. A valid loadout contains 1 to 4 skills.

Errors: `ErrorResponse`.

- `404 pet_not_found`: pet does not exist.
- `400 invalid_skill_loadout`: loadout is empty or contains more than four IDs.
- `400 skill_not_learned`: at least one requested skill is not learned by the pet.

## Battles

### `createBattle` - `POST /battles`

Request body: `CreateBattleRequest`.

```json
{
  "challenger_pet_id": "pet-a",
  "defender_pet_id": "pet-b"
}
```

Success: `201 Created` with `BattleView`. Battle creation snapshots both pets into full-HP battle state, syncs equipped skills, sets each pet's `last_battle_at`, and persists a battle row with serialized runtime state.

Errors: `ErrorResponse`.

- `400 same_pet`: challenger and defender are the same pet.
- `404 pet_not_found`: a requested pet does not exist.
- `409 stray_pet`: either pet is unowned or stray.
- `409 level_difference_too_high`: pet levels differ by more than 15.
- `409 battle_not_enough_energy`: either pet has less than 30 energy.
- `409 battle_not_healthy_enough`: either pet has less than 50 health.
- `409 no_equipped_skills`: either pet has no equipped skills after skill sync.
- `429 battle_cooldown`: either pet battled less than 5 minutes ago.
- `500 battle_persistence_error`: battle state could not be persisted.

### `getBattle` - `GET /battles/{id}`

Success: `200 OK` with `BattleView`.

Errors: `ErrorResponse`.

- `404 battle_not_found`: battle row does not exist or persisted runtime state is unavailable.

### `resolveBattleTurn` - `POST /battles/{id}/turn`

Request body: `ResolveBattleTurnRequest`.

```json
{
  "challenger_skill_id": "ground_quake_claw",
  "defender_skill_id": "electric_shock_bite"
}
```

Success: `200 OK` with updated `BattleView`. The handler resolves one full turn, appends a turn log, updates persisted battle state, and applies rewards only if the turn finishes the battle.

Errors: `ErrorResponse`.

- `404 battle_not_found`: battle does not exist.
- `400 invalid_skill_selection`: requested skill is not currently equipped by that pet.
- `409 battle_finished`: battle is already finished.
- `500 battle_persistence_error`: battle state could not be parsed or persisted, or rewards could not be applied.
