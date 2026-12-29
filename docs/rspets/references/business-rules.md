# Business Rules

This guide describes behavior implemented by `src/http_server/store/` and exposed through the HTTP handlers.

## Persistence And Startup

- Pet data is stored in SQLite under the host data directory, normally `~/.rspets/pets.db`.
- The Pet Simulation HTTP server port is loaded from `pet_server_port` in the `rspets` configuration and defaults to `3000`.
- The server URL in `openapi.json` documents that default local port only; it does not override runtime configuration.
- When a config file is supplied with `rspets -c`, the file's `pet_server_port` controls the listening port. Without an explicit config file, `rspets` looks for `~/.rspets/config.toml`, then `~/.rspets/config.json`, then falls back to defaults.
- Startup creates tables for users, pets, species templates, skills, pet skills, user resources, and battles.
- Startup adds missing pet and user resource columns for older databases.
- Seeded skills and species templates are inserted or replaced on startup.
- A legacy `pets.json` file is migrated into SQLite as stray pets, then renamed to `pets.json.migrated`.
- If only `pets.json.migrated` exists and the pet table is empty, startup rebuilds pets from that backup.
- Legacy species names are mapped to seeded templates; unknown species become `normal_001`.
- Legacy pets without IVs receive randomized IVs from 0 to 31 and learn level-appropriate template skills during migration.

## Users And Ownership

- Users have UUID `id`, free-form `name`, and RFC 3339 `created_at`.
- Deleting a user does not delete pets. It converts that user's pets into strays.
- A stray pet has `owner_id = null` or `is_stray = true`.
- Adoption is allowed only for stray pets and an existing target user.
- Transfer is allowed only for owned, non-stray pets and an existing target user.
- Gacha-created pets are owned immediately and are not stray.

## Read-Time Decay And Daily Reset

Pet reads apply two derived transformations before returning:

- Offline decay based on whole hours since `last_interacted_at`, or `adopted_at` when no interaction exists.
- Daily XP reset based on UTC day boundary.

Decay behavior:

- Hunger decreases by 3 per elapsed hour.
- Happiness decreases by 2 per elapsed hour.
- Cleanliness decreases by 2 per elapsed hour.
- Energy recovers by 10 per elapsed hour, capped at `100 + level * 2`.
- Health drops by `2 * hours * neglect_count`, where neglect counts hunger below 30, happiness below 20, and cleanliness below 20.

Daily reset behavior:

- `daily_exp_gained` resets to 0 when `last_daily_reset` is before the current UTC day start or absent.
- `last_daily_reset` is set to the current UTC day start.

Read endpoints return the transformed pet, but do not persist the transformed stats. Mutating endpoints load the same transformed state and then persist their action result.

## Mood

`Pet::mood()` returns the first matching condition:

- `critical`: health below 20.
- `sick`: health below 40.
- `starving`: hunger below 20.
- `hungry`: hunger below 40.
- `exhausted`: energy below 20.
- `depressed`: happiness below 20.
- `sad`: happiness below 40.
- `filthy`: cleanliness below 30.
- `ecstatic`: hunger, happiness, energy, and health are all above 80.
- `happy`: happiness above 70 and energy above 50.
- `sleepy`: energy below 40.
- `content`: fallback.

## Gacha

- A user may own at most 15 pets.
- Gacha is user-scoped and has a 10-minute cooldown from `user_resources.last_gacha_at`.
- The first gacha roll is free and sets `starter_gacha_claimed = true`.
- Later rolls cost 50 Pet Coins.
- Duplicate species for the same owner do not create a pet. They return `pet: null`, refund 10 Pet Coins, and still consume the roll.
- New pets start at level 1, experience 0, hunger 80, happiness 80, max energy, health 100, cleanliness 100, random IVs from 0 to 31, zero EVs, and no interaction timestamps.
- New pets learn level-appropriate skills immediately and auto-equip up to four skills.
- Rarity roll odds are:
  - Common: 60 percent.
  - Rare: 25 percent.
  - Epic: 12 percent.
  - Legendary: 3 percent.
- If the pity counter is at least 29, the next roll is Epic unless a 3 in 15 Legendary upgrade succeeds.
- If the pity counter is at least 89, the next roll is Epic unless a 10 percent Legendary upgrade succeeds.
- The pity counter resets on Epic or Legendary and increments on Common or Rare.

## Interactions

All interactions require an owned, non-stray pet and observe a 2-minute global interaction cooldown from `last_interacted_at`.

XP-granting interactions are capped by `daily_exp_gained <= 300`. If the pet has some remaining budget, the actual XP gain is capped to that remaining budget.

| Action | Cooldown | Energy requirement | XP | Stat effects |
| --- | --- | --- | --- | --- |
| `feed` | Global only | 0 | 0 | hunger `+25`, health `+5`, energy `+5` |
| `play` | 5 minutes | 15 | 10 | happiness `+20`, energy `-15`, hunger `-10` |
| `sleep` | Global only | 0 | 0 | energy `+30 + level * 2`, health `+5`, hunger `-5` |
| `groom` | 10 minutes | 0 | 5 | cleanliness `100`, happiness `+10`, health `+5` |
| `train` | 10 minutes | 20 | 20 | energy `-20`, hunger `-10`, happiness `+5` |
| `heal` | Global only | 0 | 0 | health `+30`, energy `-10`, hunger `-5`; rejected at health 90 or above |
| `explore` | 15 minutes | 30 | 15 to 25 | energy `-25`, hunger `-10`, cleanliness `-10`, plus a random event |

Explore random events:

- Rolls below 15 add happiness `+15`.
- Rolls from 15 through 29 reduce health by 10.
- Other rolls apply only the base explore changes.

Successful XP-granting interactions synchronize skills after level changes, so newly unlocked skills can appear immediately.

## Experience And Levels

- `experience` stores progress toward the next level, not lifetime XP.
- Level-up threshold is `level * 100`.
- When experience reaches the threshold, experience is reduced by the threshold and level increments. This repeats while enough experience remains.
- Daily XP budget is tracked in `daily_exp_gained` and capped at 300 per UTC day.

## Species And Skills

- Species templates define element, rarity, base stats, serialized skill pool, and description.
- The seeded catalog includes Normal, Fire, Water, Grass, Electric, Ice, Ground, and Flying elements.
- Skills have category `physical`, `special`, or `status`; element; power; accuracy; optional JSON effect; and description.
- Pets learn every template skill whose `learn_level` is less than or equal to current pet level.
- Skill sync ignores missing skill IDs in a template pool.
- Equipment is auto-filled when empty or below four skills.
- Equipment is capped to four skills.
- Manual equipment replacement must contain 1 to 4 learned skill IDs.

## Battle Eligibility

Battle creation requires:

- Two distinct pet IDs.
- Both pets exist.
- Both pets are owned and not stray.
- Both pets have at least 30 energy.
- Both pets have at least 50 health.
- Level difference is 15 or lower.
- Neither pet is inside the 5-minute battle cooldown.
- Both pets have at least one equipped skill after skill sync.

Creating a battle updates both pets' `last_battle_at` immediately and persists the battle runtime state. Battles start at turn 1 with each side at full calculated battle HP.

## Battle Turn Resolution

- Each `POST /battles/{id}/turn` resolves one full turn.
- Each side must choose one currently equipped skill.
- Action order is descending effective Speed; ties are random.
- A side that has already fainted records a no-action event.
- Freeze prevents action unless a 20 percent thaw succeeds.
- Paralysis prevents action 25 percent of the time.
- Accuracy below 100 rolls against 1 to 100. Accuracy 100 or higher always hits.
- Damage uses level, skill power, offensive and defensive stats, stat stages, element effectiveness, same-type attack bonus, random factor, and critical multiplier.
- Critical chance is 6.25 percent and critical multiplier is 1.5.
- Same-type attack bonus is 1.5 when the skill element matches the actor element.
- Damage is at least 1 for non-status damaging moves with nonzero effectiveness.
- Fire attacks clear Freeze from the target.
- Status and stage effects are applied after hit and damage if their chance roll succeeds.
- Stat stages clamp from -6 to 6.
- Burn reduces Attack and Special Attack effective stats to 70 percent.
- Paralysis reduces Speed effective stat to 50 percent.

Element chart:

- Fire beats Grass and Ice; Fire is resisted by Water.
- Water beats Fire and Ground; Water is resisted by Grass.
- Grass beats Water and Ground; Grass is resisted by Fire and Flying.
- Electric beats Water and Flying; Electric has no effect on Ground.
- Ice beats Grass, Ground, and Flying.
- Ground beats Fire and Electric; Ground is resisted by Grass and has no effect on Flying.
- Flying beats Grass and Ground; Flying is resisted by Electric.
- Other combinations are neutral.

End-of-turn status effects:

- Poison deals 6 percent of max HP, rounded up.
- Burn deals 3 percent of max HP, rounded up.
- Paralysis and Freeze deal no end-of-turn damage.
- If status damage causes a faint, the opposing pet wins.

## Battle Rewards

Rewards are applied only when a resolved turn finishes the battle:

- Winner gains `50 + loser.level * 2` XP, capped by daily XP budget.
- Loser gains `10 + winner.level` XP, capped by daily XP budget.
- Winner owner gains 5 Pet Coins.
- Loser owner gains 1 Pet Coin.
- Winner gains 1 EV based on the defeated species' strongest base stat.
- EV total is capped at 510, and each EV stat is capped at 252.
- Both pets sync skills and persist updated `last_battle_at`.

The battle runtime state stores current HP, status, stages, equipped skill snapshots, and turn logs. It is serialized into the `battles.battle_log` column.
