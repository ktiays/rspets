---
name: rspets
description: Reference the rspets Pet Simulation API, including endpoints, models, gacha rules, care interactions, skill equipment, and battle behavior.
---

# rspets Pets

Use this generated skill when working with the `rspets` Pet Simulation HTTP API, OpenAPI contract, pet storage behavior, gacha flow, care interactions, skill loadouts, or battle rules.

## Sources Of Truth

- `openapi.json` is the machine-readable API contract.
- `src/http_server/openapi.rs` declares operation IDs, tags, request bodies, and response shapes.
- `src/http_server/models.rs` defines serialized request, response, entity, enum, and battle models.
- `src/main.rs` loads startup configuration and passes `pet_server_port` to the HTTP server.
- `src/http_server/` implements route behavior, persistence, errors, gacha, care, skills, and battles.

## Quick Flow

1. Create a user with `POST /users`.
2. Roll the first free pet with `POST /pets/gacha`.
3. Read pets with `GET /pets`, `GET /pets/{id}`, or `GET /pets/{id}/status`.
4. Use care endpoints to adjust stats and gain experience.
5. Read and replace skill equipment with the pet skill endpoints.
6. Create and resolve battles with `/battles`.

## Guardrails

- Gacha is the supported public path for creating new owned pets.
- Most care, skill, and battle actions require owned pets; stray pets are rejected.
- Simple user and pet CRUD routes return bare `404` or `400` statuses in several cases, not `ErrorResponse`.
- Read APIs apply decay and daily reset in returned data, but only mutating flows persist changed pet state.
- The actual HTTP port is selected from `rspets` startup configuration. `openapi.json` shows `http://localhost:3000` only as the default local server, not as a deployment authority.
- Keep endpoint coverage synchronized with `openapi.json` when API routes change.

## References

- [API reference](references/api.md)
- [Business rules](references/business-rules.md)
- [Model guide](references/models.md)
